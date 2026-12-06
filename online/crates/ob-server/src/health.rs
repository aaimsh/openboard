//! `ob-server check`: whether the server at `OB_BIND` answers `/readyz` (its database is
//! reachable). Plain blocking TCP, so the check needs nothing the image doesn't have.
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::time::Duration;

/// Where to ask: the bind address, with "every address" (`0.0.0.0`, `[::]`) made this machine.
pub fn local_address(bind: &str) -> Option<SocketAddr> {
    let mut addr = bind.to_socket_addrs().ok()?.next()?;
    if addr.ip().is_unspecified() {
        addr.set_ip(match addr.ip() {
            IpAddr::V4(_) => IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(_) => IpAddr::V6(Ipv6Addr::LOCALHOST),
        });
    }
    Some(addr)
}

/// True when `GET /readyz` answers 200 within `timeout`.
pub fn ready(bind: &str, timeout: Duration) -> bool {
    let Some(addr) = local_address(bind) else { return false };
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, timeout) else { return false };
    if stream.set_read_timeout(Some(timeout)).is_err() || stream.set_write_timeout(Some(timeout)).is_err() {
        return false;
    }
    if stream.write_all(b"GET /readyz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n").is_err() {
        return false;
    }
    let mut head = [0u8; 16];
    let mut read = 0;
    while read < head.len() {
        match stream.read(&mut head[read..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => read += n,
        }
    }
    let status = String::from_utf8_lossy(&head[..read]);
    status.starts_with("HTTP/1.1 200") || status.starts_with("HTTP/1.0 200")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn the_check_asks_this_machine_when_the_server_listens_everywhere() {
        assert_eq!(local_address("0.0.0.0:8787"), Some("127.0.0.1:8787".parse().unwrap()));
        assert_eq!(local_address("[::]:8787"), Some("[::1]:8787".parse().unwrap()));
        assert_eq!(local_address("127.0.0.1:9000"), Some("127.0.0.1:9000".parse().unwrap()));
        assert_eq!(local_address("not an address"), None);
    }

    fn answering(status: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let bind = listener.local_addr().unwrap().to_string();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut request = [0u8; 256];
                let _ = stream.read(&mut request);
                let _ = stream.write_all(format!("HTTP/1.1 {status}\r\ncontent-length: 2\r\n\r\nok").as_bytes());
            }
        });
        bind
    }

    #[test]
    fn ready_means_readyz_answered_200() {
        assert!(ready(&answering("200 OK"), Duration::from_secs(5)));
        assert!(!ready(&answering("503 Service Unavailable"), Duration::from_secs(5)));
        let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
        assert!(!ready(&closed, Duration::from_secs(1)));
    }
}
