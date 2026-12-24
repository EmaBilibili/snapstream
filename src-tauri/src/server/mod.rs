pub mod rate_limit;
pub mod routes;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio::sync::Semaphore;

use crate::config::MAX_SERVER_CONNECTIONS;
use crate::models::NetworkIpInfo;
use crate::server::rate_limit::{trust_proxy_enabled, AuthRateLimiter};
use crate::services::events::ProgressSink;
use crate::state::AppState;

/// Determines the primary local IP address via a non-sending UDP route lookup.
pub fn get_primary_local_ip() -> String {
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if socket.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = socket.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    list_local_ips()
        .into_iter()
        .find(|i| i.kind == "lan")
        .map(|i| i.ip)
        .unwrap_or_else(|| "127.0.0.1".to_string())
}

fn classify_ipv4(ip: Ipv4Addr) -> &'static str {
    let octets = ip.octets();
    if octets[0] == 100 && (64..=127).contains(&octets[1]) {
        "tailscale"
    } else if ip.is_private() {
        "lan"
    } else {
        "other"
    }
}

/// Lists non-loopback IPv4 interfaces classified as `lan`, `tailscale`, or `other`.
pub fn list_local_ips() -> Vec<NetworkIpInfo> {
    let mut results: Vec<NetworkIpInfo> = Vec::new();

    #[cfg(unix)]
    {
        // SAFETY: `getifaddrs` allocates a linked list of interface addresses which we
        // iterate read-only and always release with `freeifaddrs`.
        unsafe {
            let mut ifaddrs: *mut libc::ifaddrs = std::ptr::null_mut();
            if libc::getifaddrs(&mut ifaddrs) == 0 && !ifaddrs.is_null() {
                let mut cur = ifaddrs;
                while !cur.is_null() {
                    let ifa = &*cur;
                    if !ifa.ifa_addr.is_null() && (*ifa.ifa_addr).sa_family as i32 == libc::AF_INET
                    {
                        let sa_in = &*(ifa.ifa_addr as *const libc::sockaddr_in);
                        let ip = Ipv4Addr::from(u32::from_be(sa_in.sin_addr.s_addr));
                        if !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified() {
                            let name = if !ifa.ifa_name.is_null() {
                                std::ffi::CStr::from_ptr(ifa.ifa_name)
                                    .to_string_lossy()
                                    .to_string()
                            } else {
                                "iface".to_string()
                            };
                            let ip_str = ip.to_string();
                            if !results.iter().any(|r| r.ip == ip_str) {
                                let kind = classify_ipv4(ip).to_string();
                                results.push(NetworkIpInfo {
                                    name,
                                    ip: ip_str,
                                    kind,
                                });
                            }
                        }
                    }
                    cur = ifa.ifa_next;
                }
                libc::freeifaddrs(ifaddrs);
            }
        }
    }

    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_SUCCESS};
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
            GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
        };
        use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
        use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

        let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        let mut buf_len: u32 = 16 * 1024;
        let mut aligned_buf: Vec<u64> = Vec::new();

        // SAFETY: `GetAdaptersAddresses` writes into our 8-byte-aligned owned buffer up to
        // `buf_len` bytes, and we retry with the exact required size on `ERROR_BUFFER_OVERFLOW`.
        let status = unsafe {
            let mut res = ERROR_BUFFER_OVERFLOW;
            for _ in 0..3 {
                let words = (buf_len as usize).div_ceil(std::mem::size_of::<u64>());
                aligned_buf.resize(words, 0);
                res = GetAdaptersAddresses(
                    u32::from(AF_INET),
                    flags,
                    std::ptr::null(),
                    aligned_buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(),
                    &mut buf_len,
                );
                if res != ERROR_BUFFER_OVERFLOW {
                    break;
                }
            }
            res
        };

        if status == ERROR_SUCCESS && !aligned_buf.is_empty() {
            // SAFETY: `GetAdaptersAddresses` succeeded and initialized the linked list of
            // `IP_ADAPTER_ADDRESSES_LH` entries inside `aligned_buf`.
            unsafe {
                let mut adapter = aligned_buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
                while !adapter.is_null() {
                    let a = &*adapter;
                    if a.OperStatus == IfOperStatusUp {
                        let name = if !a.FriendlyName.is_null() {
                            let mut len = 0usize;
                            while *a.FriendlyName.add(len) != 0 {
                                len += 1;
                            }
                            let slice = std::slice::from_raw_parts(a.FriendlyName, len);
                            String::from_utf16_lossy(slice)
                        } else {
                            "adapter".to_string()
                        };

                        let mut unicast = a.FirstUnicastAddress;
                        while !unicast.is_null() {
                            let u = &*unicast;
                            let sa = u.Address.lpSockaddr;
                            if !sa.is_null() && (*sa).sa_family == AF_INET {
                                let sa_in = &*sa.cast::<SOCKADDR_IN>();
                                let ip = Ipv4Addr::from(u32::from_be(sa_in.sin_addr.S_un.S_addr));
                                if !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified()
                                {
                                    let ip_str = ip.to_string();
                                    if !results.iter().any(|r| r.ip == ip_str) {
                                        let kind = classify_ipv4(ip).to_string();
                                        results.push(NetworkIpInfo {
                                            name: name.clone(),
                                            ip: ip_str,
                                            kind,
                                        });
                                    }
                                }
                            }
                            unicast = u.Next;
                        }
                    }
                    adapter = a.Next;
                }
            }
        }
    }

    if results.is_empty() {
        if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
            if socket.connect("8.8.8.8:80").is_ok() {
                if let Ok(addr) = socket.local_addr() {
                    if let IpAddr::V4(v4) = addr.ip() {
                        if !v4.is_loopback() && !v4.is_unspecified() {
                            results.push(NetworkIpInfo {
                                name: "default".to_string(),
                                ip: v4.to_string(),
                                kind: classify_ipv4(v4).to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    results.sort_by_key(|entry| match entry.kind.as_str() {
        "lan" => 0,
        "tailscale" => 1,
        _ => 2,
    });

    results
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn service_unavailable_response() -> Vec<u8> {
    let body = r#"{"code":"service_unavailable","message":"Demasiadas conexiones simultáneas"}"#;
    format!(
        "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

/// Serves the embedded HTTP API on an already-bound `TcpListener` until `state.shutdown_token`
/// is cancelled. Enforces a concurrent connection cap and per-IP auth rate limiting.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub async fn serve_with_listener(
    listener: TcpListener,
    sink: Arc<dyn ProgressSink>,
    state: AppState,
) {
    serve_with_listener_config(
        listener,
        sink,
        state,
        Arc::new(AuthRateLimiter::new()),
        MAX_SERVER_CONNECTIONS,
        trust_proxy_enabled(),
    )
    .await;
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn serve_with_listener_config(
    listener: TcpListener,
    sink: Arc<dyn ProgressSink>,
    state: AppState,
    rate_limiter: Arc<AuthRateLimiter>,
    max_connections: usize,
    trust_proxy: bool,
) {
    let conn_semaphore = Arc::new(Semaphore::new(max_connections.max(1)));
    state.set_server_running(true);
    sink.refresh_tray(&state);
    let shutdown = state.shutdown_token.clone();

    loop {
        tokio::select! {
            _ = shutdown.cancelled() => {
                break;
            }
            accept_res = listener.accept() => {
                let (mut stream, peer_addr) = match accept_res {
                    Ok(pair) => pair,
                    Err(_) => continue,
                };

                let Ok(permit) = conn_semaphore.clone().try_acquire_owned() else {
                    tokio::spawn(async move {
                        let resp = service_unavailable_response();
                        let _ = tokio::time::timeout(
                            Duration::from_secs(2),
                            stream.write_all(&resp),
                        )
                        .await;
                        let _ = stream.shutdown().await;
                    });
                    continue;
                };

                let io = TokioIo::new(stream);
                let sink_clone = sink.clone();
                let state_clone = state.clone();
                let limiter_clone = rate_limiter.clone();
                let conn_shutdown = shutdown.clone();
                let peer_ip = peer_addr.ip();

                tokio::spawn(async move {
                    let _permit = permit;
                    let service = service_fn(move |req| {
                        let sink_inner = sink_clone.clone();
                        let state_inner = state_clone.clone();
                        let limiter_inner = limiter_clone.clone();
                        async move {
                            match tokio::time::timeout(
                                Duration::from_secs(60),
                                routes::handle_request(
                                    req,
                                    peer_ip,
                                    sink_inner,
                                    state_inner,
                                    limiter_inner,
                                    trust_proxy,
                                ),
                            )
                            .await
                            {
                                Ok(resp) => Ok::<_, std::convert::Infallible>(resp),
                                Err(_) => Ok(routes::timeout_response()),
                            }
                        }
                    });

                    let conn = http1::Builder::new()
                        .timer(TokioTimer::new())
                        .header_read_timeout(Duration::from_secs(15))
                        .keep_alive(true)
                        .serve_connection(io, service);

                    tokio::select! {
                        _ = conn_shutdown.cancelled() => {}
                        _ = conn => {}
                    }
                });
            }
        }
    }

    state.set_server_running(false);
    sink.refresh_tray(&state);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn probe_existing_snapstream_daemon(client: &reqwest::Client, port: u16) -> bool {
    let url = format!("http://127.0.0.1:{port}/api/ping");
    let Ok(resp) = client
        .get(&url)
        .timeout(Duration::from_millis(1500))
        .send()
        .await
    else {
        return false;
    };
    if resp.status() != reqwest::StatusCode::OK {
        return false;
    }
    match resp.text().await {
        Ok(body) => body.contains("SnapStream") && body.contains("ok"),
        Err(_) => false,
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn start_embedded_server(sink: Arc<dyn ProgressSink>, state: AppState) {
    let port = state.server_port;
    tauri::async_runtime::spawn(async move {
        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        let listener = match TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(e) => {
                if e.kind() == std::io::ErrorKind::AddrInUse
                    && probe_existing_snapstream_daemon(&state.http_client, port).await
                {
                    eprintln!(
                        "[SnapStream Remote] Demonio SnapStream detectado en 127.0.0.1:{port}; usando servidor activo."
                    );
                    state.set_server_running(true);
                    sink.refresh_tray(&state);
                    return;
                }
                eprintln!("[SnapStream Remote] No se pudo iniciar servidor en {addr}: {e}");
                state.set_server_running(false);
                sink.refresh_tray(&state);
                return;
            }
        };

        serve_with_listener(listener, sink, state).await;
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::Full;
    use hyper::Response;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;
    use tokio_util::bytes::Bytes;

    #[tokio::test]
    async fn http1_builder_with_tokio_timer_serves_ping_without_panic() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server_task = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let io = TokioIo::new(stream);
            let service = service_fn(|_req| async {
                Ok::<_, std::convert::Infallible>(
                    Response::builder()
                        .status(200)
                        .body(Full::new(Bytes::from_static(b"ok")))
                        .unwrap(),
                )
            });

            let _ = http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(5))
                .keep_alive(true)
                .serve_connection(io, service)
                .await;
        });

        let mut client = TcpStream::connect(addr).await.unwrap();
        client
            .write_all(b"GET /api/ping HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut resp = String::new();
        client.read_to_string(&mut resp).await.unwrap();
        server_task.await.unwrap();

        assert!(
            resp.starts_with("HTTP/1.1 200 OK"),
            "unexpected response: {resp}"
        );
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[tokio::test]
    async fn loopback_http_server_enforces_auth_rate_limit_and_retry_after() {
        use crate::services::events::HeadlessProgressSink;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let state = AppState::new(None, None);
        let valid_token = state.get_server_token();
        let shutdown_state = state.clone();
        let sink: Arc<dyn ProgressSink> = Arc::new(HeadlessProgressSink);
        let limiter = Arc::new(AuthRateLimiter::new());

        let server_task = tokio::spawn(async move {
            serve_with_listener_config(listener, sink, state, limiter, 16, false).await;
        });

        let client = reqwest::Client::new();
        let base = format!("http://{addr}");

        // 1. Three bad attempts on protected /api/downloads -> 401
        for _ in 0..3 {
            let resp = client
                .get(format!("{base}/api/downloads"))
                .bearer_auth("wrong-token")
                .send()
                .await
                .unwrap();
            assert_eq!(resp.status(), reqwest::StatusCode::UNAUTHORIZED);
        }

        // 2. Two bad Authorization headers on /api/ping -> counted as failures #4 and #5
        for _ in 0..2 {
            let resp = client
                .get(format!("{base}/api/ping"))
                .bearer_auth("still-wrong")
                .send()
                .await
                .unwrap();
            assert_eq!(resp.status(), reqwest::StatusCode::OK);
        }

        // 3. Sixth request must be rate-limited with 429 + Retry-After header
        let blocked = client
            .get(format!("{base}/api/downloads"))
            .bearer_auth(&valid_token)
            .send()
            .await
            .unwrap();
        assert_eq!(blocked.status(), reqwest::StatusCode::TOO_MANY_REQUESTS);
        let retry_after = blocked
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);
        assert!(
            (1..=15).contains(&retry_after),
            "expected Retry-After in 1..=15, got {retry_after}"
        );

        shutdown_state.shutdown_token.cancel();
        let _ = server_task.await;
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[tokio::test]
    async fn probe_existing_snapstream_daemon_distinguishes_snapstream_from_other_servers() {
        use crate::services::events::HeadlessProgressSink;

        // 1. Live SnapStream server -> detected as true
        let snap_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let snap_port = snap_listener.local_addr().unwrap().port();
        let state = AppState::new(None, None);
        let shutdown_state = state.clone();
        let sink: Arc<dyn ProgressSink> = Arc::new(HeadlessProgressSink);
        let snap_task = tokio::spawn(async move {
            serve_with_listener(snap_listener, sink, state).await;
        });

        let client = reqwest::Client::new();
        assert!(probe_existing_snapstream_daemon(&client, snap_port).await);

        shutdown_state.shutdown_token.cancel();
        let _ = snap_task.await;

        // 2. Unrelated HTTP 200 server -> returns false
        let other_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let other_port = other_listener.local_addr().unwrap().port();
        let other_task = tokio::spawn(async move {
            let (stream, _) = other_listener.accept().await.unwrap();
            let io = TokioIo::new(stream);
            let service = service_fn(|_req| async {
                Ok::<_, std::convert::Infallible>(
                    Response::builder()
                        .status(200)
                        .body(Full::new(Bytes::from_static(
                            b"{\"status\":\"ok\",\"app\":\"Other\"}",
                        )))
                        .unwrap(),
                )
            });
            let _ = http1::Builder::new()
                .timer(TokioTimer::new())
                .serve_connection(io, service)
                .await;
        });

        assert!(!probe_existing_snapstream_daemon(&client, other_port).await);
        let _ = other_task.await;
    }
}
