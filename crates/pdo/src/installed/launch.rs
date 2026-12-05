//! Starting an extension's process and judging what it declares: the steps
//! every gesture that runs an executable begins with.

use std::path::Path;
use std::sync::atomic::Ordering;

use pdo_extension_api::channel::{Handshake, CHANNEL_VERSION};
use pdo_kernel::registration::{check_manifests, RegistrationError};

use super::channel::Process;
use super::refusal::Refusal;
use super::store::Origin;
use super::supervisor::{Entry, ExtensionSupervisor, Launched, Target, RESERVED_IDS};
use super::view::ExtensionState;
use super::wire;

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
        let mut process = Process::spawn(label, executable, cwd, &listener, &secret, &host_socket)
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
        check_manifests([&handshake.manifest]).map_err(|e| match e {
            RegistrationError::IncompatibleApi { .. }
            | RegistrationError::UnreadableApiVersion { .. } => Refusal::Invalid(e.to_string()),
            other => Refusal::Invalid(other.to_string()),
        })
    }

    /// Claim the id of `handshake` for a new entry, or say why it is not free.
    pub(super) fn reserve(&self, handshake: &Handshake, path: &Path) -> Result<(), Refusal> {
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
        entries.push(Entry {
            id: id.clone(),
            name: handshake.manifest.name.clone(),
            version: handshake.manifest.version.clone(),
            origin: Origin::File {
                path: path.display().to_string(),
            },
            state: ExtensionState::Starting,
            detail: None,
            link: None,
            pid: None,
            stop: None,
            record: None,
        });
        Ok(())
    }

    /// Stop a process that was refused, and forget its channel.
    pub(super) async fn discard(&self, launched: &mut Launched) {
        launched.process.stop().await;
        self.host.forget(&launched.target.secret);
        let _ = std::fs::remove_file(&launched.target.socket);
    }
}
