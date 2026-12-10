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

/// Spawn the process, again while its executable is busy (`ETXTBSY`): the
/// executable was just written (installed, swapped), and a fork of another
/// thread of the daemon, at that instant, still holds its descriptor open for
/// writing until it execs. The exec fails before the executable runs, so a new
/// spawn repeats nothing; the descriptor closes within milliseconds.
async fn spawn_past_busy_text(
    mut spawn: impl FnMut() -> std::io::Result<Process>,
) -> std::io::Result<Process> {
    let mut attempts = 0;
    loop {
        match spawn() {
            Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) && attempts < 100 => {
                attempts += 1;
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            other => return other,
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
        let mut process = spawn_past_busy_text(|| {
            Process::spawn(label, executable, cwd, &listener, &secret, &host_socket)
        })
        .await
        .map_err(|e| {
            self.host.forget(&secret);
            Refusal::Handshake(format!("cannot start {}: {e}", executable.display()))
        })?;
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

    /// Stop a process that was refused, and forget its channel.
    pub(super) async fn discard(&self, launched: &mut Launched) {
        launched.process.stop().await;
        self.host.forget(&launched.target.secret);
        let _ = std::fs::remove_file(&launched.target.socket);
    }
}
