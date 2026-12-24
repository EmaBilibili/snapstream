pub mod routes;

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use tauri::AppHandle;
use tokio::net::TcpListener;

use crate::models::NetworkIpInfo;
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
pub fn start_embedded_server(app: AppHandle, state: AppState) {
    let port = state.server_port;
    tauri::async_runtime::spawn(async move {
        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        let listener = match TcpListener::bind(addr).await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[SnapStream Remote] No se pudo iniciar servidor en {addr}: {e}");
                state.set_server_running(false);
                crate::platform::tray::refresh_tray_status(&app, &state);
                return;
            }
        };

        state.set_server_running(true);
        crate::platform::tray::refresh_tray_status(&app, &state);
        let shutdown = state.shutdown_token.clone();

        loop {
            tokio::select! {
                _ = shutdown.cancelled() => {
                    break;
                }
                accept_res = listener.accept() => {
                    let (stream, _) = match accept_res {
                        Ok(pair) => pair,
                        Err(_) => continue,
                    };
                    let io = TokioIo::new(stream);
                    let app_clone = app.clone();
                    let state_clone = state.clone();
                    let conn_shutdown = shutdown.clone();

                    tauri::async_runtime::spawn(async move {
                        let service = service_fn(move |req| {
                            let app_inner = app_clone.clone();
                            let state_inner = state_clone.clone();
                            async move {
                                match tokio::time::timeout(
                                    Duration::from_secs(60),
                                    routes::handle_request(req, app_inner, state_inner),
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
        crate::platform::tray::refresh_tray_status(&app, &state);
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
}
