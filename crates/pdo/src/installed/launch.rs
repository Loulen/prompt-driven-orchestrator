//! Starting an extension's process and judging what it declares: the steps
//! every gesture that runs an executable begins with.

use std::path::Path;
use std::sync::atomic::Ordering;

use pdo_extension_api::channel::{Handshake, CHANNEL_VERSION};
use pdo_extension_api::{accepts_contract, CONTRACT_VERSION};
use pdo_kernel::registration::check_identities;

use super::channel::Process;
use super::refusal::Refusal;
use super::store::Origin;
use super::supervisor::{Entry, ExtensionSupervisor, Launched, Target, RESERVED_IDS};
use super::wire;

/// How many times a start refused with `ETXTBSY` is tried again.
const BUSY_TEXT_RETRIES: u32 = 10;

/// Run `spawn`, trying again while the executable is "Text file busy". An
/// executable just copied (an install's staging folder) can still be open for
/// writing in a child another thread forked meanwhile, until that child execs
/// and closes it: a short wait clears it, never a real failure.
async fn spawn_past_busy_text<T>(
    mut spawn: impl FnMut() -> std::io::Result<T>,
) -> std::io::Result<T> {
    let mut tries = 0;
    loop {
        match spawn() {
            Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) && tries < BUSY_TEXT_RETRIES => {
                tries += 1;
                tokio::time::sleep(std::time::Duration::from_millis(20 * u64::from(tries))).await;
            }
            result => return result,
        }
    }
}

impl ExtensionSupervisor {
    /// Start `executable` and wait for its handshake.
    pub(super) async fn launch(
        &self,
        label: &str,
        executable: &Path,
        cwd: &Path,
    ) -> Result<Launched, Refusal> {
        let sockets = self.sockets()?;
        let name = format!("ext-{}", self.next_socket.fetch_add(1, Ordering::Relaxed));
        let (listener, socket) = sockets
            .bind(&name)
            .map_err(|e| Refusal::Disk(format!("cannot create the channel: {e}")))?;
        let secret =
            uuid::Uuid::new_v4().simple().to_string() + &uuid::Uuid::new_v4().simple().to_string();
        self.host.admit(&secret);
        let host_socket = sockets.socket("host");
        let mut process = match spawn_past_busy_text(|| {
            Process::spawn(label, executable, cwd, &listener, &secret, &host_socket)
        })
        .await
        {
            Ok(process) => process,
            Err(e) => {
                self.host.forget(&secret);
                return Err(Refusal::Handshake(format!(
                    "cannot start {}: {e}",
                    executable.display()
                )));
            }
        };
        // The process holds its own copy of the listening socket.
        drop(listener);
        let target = Target { socket, secret };
        match wire::handshake(&target, &mut process, wire::HANDSHAKE_DEADLINE).await {
            Ok(handshake) => Ok(Launched {
                process,
                target,
                handshake,
            }),
            Err(why) => {
                process.stop().await;
                self.host.forget(&target.secret);
                let _ = std::fs::remove_file(&target.socket);
                Err(Refusal::Handshake(why))
            }
        }
    }

    /// The checks of a manifest at startup, for this one.
    pub(super) fn check(&self, handshake: &Handshake) -> Result<(), Refusal> {
        if handshake.channel != CHANNEL_VERSION {
            return Err(Refusal::Invalid(format!(
                "it speaks version {} of the extension channel, this PDO speaks version {CHANNEL_VERSION}",
                handshake.channel
            )));
        }
        check_identities([&handshake.manifest]).map_err(|e| Refusal::Invalid(e.to_string()))?;
        // The one compatibility rule: the Version de contrat. The Rust API
        // version a compiled extension requires does not apply to a process.
        let Some(built_for) = handshake.contract else {
            return Err(Refusal::Invalid(format!(
                "it was built before the extension API had a contract version, and this PDO \
                 speaks extension API {CONTRACT_VERSION}: the extension is too old, ask its \
                 author for a new build"
            )));
        };
        accepts_contract(built_for).map_err(|why| Refusal::Invalid(why.to_string()))
    }

    /// Claim the id of `handshake` for a new entry, or say why it is not free.
    pub(super) fn reserve(&self, handshake: &Handshake, origin: Origin) -> Result<(), Refusal> {
        let id = &handshake.manifest.id;
        if RESERVED_IDS.contains(&id.as_str()) {
            return Err(Refusal::Reserved(id.clone()));
        }
        let mut entries = self.entries();
        if entries.iter().any(|e| &e.id == id) {
            return Err(Refusal::IdTaken {
                id: id.clone(),
                compiled: false,
            });
        }
        if self.extensions.contains(id) {
            return Err(Refusal::IdTaken {
                id: id.clone(),
                compiled: true,
            });
        }
        entries.push(Entry::new(
            id,
            &handshake.manifest.name,
            &handshake.manifest.version,
            origin,
            None,
        ));
        Ok(())
    }

    /// Tell the process `launched`, accepted as extension `id`, to start on its
    /// data folder. From here it speaks for `id`: its `start` may already call
    /// the Host.
    pub(super) async fn start_as(&self, id: &str, launched: &mut Launched) -> Result<(), Refusal> {
        let data_dir = self.paths()?.data_root.join(id);
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| Refusal::Disk(format!("cannot create the data folder of `{id}`: {e}")))?;
        self.host.name(&launched.target.secret, id);
        wire::start(&launched.target, &mut launched.process, &data_dir).await
    }

    /// Stop a process that was refused, and forget its channel.
    pub(super) async fn discard(&self, launched: &mut Launched) {
        launched.process.stop().await;
        self.host.forget(&launched.target.secret);
        let _ = std::fs::remove_file(&launched.target.socket);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn busy() -> std::io::Error {
        std::io::Error::from_raw_os_error(libc::ETXTBSY)
    }

    #[tokio::test]
    async fn a_busy_executable_is_started_once_it_frees() {
        let mut calls = 0;
        let started = spawn_past_busy_text(|| {
            calls += 1;
            if calls < 3 {
                Err(busy())
            } else {
                Ok(calls)
            }
        })
        .await;
        assert_eq!(started.unwrap(), 3);
    }

    #[tokio::test]
    async fn another_error_is_not_tried_again() {
        let mut calls = 0;
        let started: std::io::Result<()> = spawn_past_busy_text(|| {
            calls += 1;
            Err(std::io::Error::from(std::io::ErrorKind::NotFound))
        })
        .await;
        assert!(started.is_err());
        assert_eq!(calls, 1);
    }

    #[tokio::test]
    async fn a_busy_executable_that_stays_busy_fails_in_the_end() {
        let mut calls = 0;
        let started: std::io::Result<()> = spawn_past_busy_text(|| {
            calls += 1;
            Err(busy())
        })
        .await;
        assert_eq!(started.unwrap_err().raw_os_error(), Some(libc::ETXTBSY));
        assert_eq!(calls, BUSY_TEXT_RETRIES + 1);
    }
}
