#![forbid(unsafe_code)]

//! A deliberately narrow connectivity helper. It tests only a fixed set of public Roblox
//! service endpoints over TCP/443; it does not scan ports or enumerate hosts.

use std::{
    net::{TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

pub const ROBLOX_ENDPOINTS: [&str; 3] = [
    "www.roblox.com",
    "apis.roblox.com",
    "setup.rbxcdn.com",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeStatus {
    Connected,
    DnsFailed,
    Unreachable,
}

#[derive(Debug, Clone)]
pub struct EndpointProbe {
    pub host: &'static str,
    pub port: u16,
    pub status: ProbeStatus,
    pub elapsed: Option<Duration>,
}

/// Tests the fixed Roblox HTTPS endpoints using one TCP connection attempt each.
pub fn probe_known_roblox_endpoints(timeout: Duration) -> Vec<EndpointProbe> {
    ROBLOX_ENDPOINTS
        .iter()
        .map(|host| {
            let started = Instant::now();
            let addresses = match (*host, 443).to_socket_addrs() {
                Ok(addresses) => addresses.collect::<Vec<_>>(),
                Err(_) => {
                    return EndpointProbe {
                        host,
                        port: 443,
                        status: ProbeStatus::DnsFailed,
                        elapsed: None,
                    };
                }
            };

            for address in addresses {
                if TcpStream::connect_timeout(&address, timeout).is_ok() {
                    return EndpointProbe {
                        host,
                        port: 443,
                        status: ProbeStatus::Connected,
                        elapsed: Some(started.elapsed()),
                    };
                }
            }

            EndpointProbe {
                host,
                port: 443,
                status: ProbeStatus::Unreachable,
                elapsed: Some(started.elapsed()),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_uses_only_the_allowlisted_https_services() {
        assert_eq!(ROBLOX_ENDPOINTS, [
            "www.roblox.com",
            "apis.roblox.com",
            "setup.rbxcdn.com",
        ]);
        assert!(ROBLOX_ENDPOINTS.iter().all(|host| !host.contains('*')));
    }
}
