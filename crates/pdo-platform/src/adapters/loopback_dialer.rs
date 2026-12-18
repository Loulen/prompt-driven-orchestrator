//! The app of a mount de port on the daemon's own machine: a TCP connection to
//! `127.0.0.1:<port>`, never another host, so the proxy is no bridge to the
//! daemon's network.

use std::time::Duration;

use crate::application::ports::{BoxFuture, DialError, PortDialer, PortStream};
use crate::domain::page_mount::PageMount;
use crate::domain::port_proxy::DialCause;

/// How long a connection to the app may take before its 502.
const DIAL_TIMEOUT: Duration = Duration::from_secs(5);

pub struct LoopbackDialer {
    /// The daemon's machine, as its 502 names it.
    machine: String,
    /// The port PDO itself listens on: never an app's, or the mount would
    /// open PDO's API at another origin.
    daemon_port: u16,
}

impl LoopbackDialer {
    /// A dialer whose 502 names `host_name`, the daemon's machine, which
    /// never reaches `daemon_port`, PDO's own.
    pub fn new(host_name: Option<String>, daemon_port: u16) -> Self {
        let host = host_name
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty());
        // Between backticks, the host name reads as code on the 502.
        let machine = match host {
            Some(host) => format!("`{host}`, the daemon's machine"),
            None => "the daemon's machine".to_string(),
        };
        Self {
            machine,
            daemon_port,
        }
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
                cause: DialCause::NothingListens,
                port,
                machine: self.machine.clone(),
                reason,
            };
            if port == self.daemon_port {
                return Err(refused(format!(
                    "port {port} is the daemon's own, never an app's"
                )));
            }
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
