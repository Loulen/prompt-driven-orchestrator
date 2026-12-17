//! The app of a mount de port on the daemon's own machine: a TCP connection to
//! `127.0.0.1:<port>`, never another host, so the proxy is no bridge to the
//! daemon's network.

use std::time::Duration;

use crate::application::ports::{BoxFuture, DialError, PortDialer, PortStream};
use crate::domain::page_mount::PageMount;

/// How long a connection to the app may take before its 502.
const DIAL_TIMEOUT: Duration = Duration::from_secs(5);

pub struct LoopbackDialer {
    /// The daemon's machine, as its 502 names it.
    machine: String,
}

impl LoopbackDialer {
    /// A dialer whose 502 names `host_name`, the daemon's machine.
    pub fn new(host_name: Option<String>) -> Self {
        let machine = match host_name {
            Some(name) if !name.trim().is_empty() => {
                format!("{} (the PDO daemon's machine)", name.trim())
            }
            _ => "the PDO daemon's machine".to_string(),
        };
        Self { machine }
    }
}

impl PortDialer for LoopbackDialer {
    fn dial<'a>(
        &'a self,
        _mount: &'a PageMount,
        port: u16,
    ) -> BoxFuture<'a, Result<Box<dyn PortStream>, DialError>> {
        Box::pin(async move {
            let refused = |reason: String| DialError {
                port,
                machine: self.machine.clone(),
                reason,
            };
            let connect = tokio::net::TcpStream::connect(("127.0.0.1", port));
            match tokio::time::timeout(DIAL_TIMEOUT, connect).await {
                Ok(Ok(stream)) => {
                    let _ = stream.set_nodelay(true);
                    Ok(Box::new(stream) as Box<dyn PortStream>)
                }
                Ok(Err(e)) => Err(refused(e.to_string())),
                Err(_) => Err(refused(format!(
                    "no answer within {} s",
                    DIAL_TIMEOUT.as_secs()
                ))),
            }
        })
    }
}
