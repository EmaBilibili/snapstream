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
                return;
            }
        };

        state.set_server_running(true);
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
