//! Installing what a Source published: the executable is already downloaded
//! and checked against the index's digest (`marketplace/`); here the
//! process that starts must also be the extension the index announced.

use std::path::PathBuf;
use std::sync::Arc;

use pdo_extension_api::channel::Handshake;

use super::powers::{Added, Declaration};
use super::refusal::{Refusal, EXECUTABLE_NAME};
use super::store::Origin;
use super::supervisor::ExtensionSupervisor;
use super::view::ExtensionView;

/// What a Source's index announces the executable will declare at its
/// handshake.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The Version de contrat (`MAJOR.MINOR`) the handshake must declare.
    pub contract: String,
    /// `None`: the index declares no hook.
    pub hooks: Option<Vec<String>>,
    /// The kinds the index says it adds (a screen, a Settings page, commands,
    /// web addresses, skills): the Administrator confirmed them.
    pub adds: Added,
}

impl Declared {
    /// The handshake must say what the index said, or the install is refused:
    /// a Source cannot announce one extension and ship another.
    pub(super) fn check(&self, handshake: &Handshake) -> Result<(), Refusal> {
        let manifest = &handshake.manifest;
        let differs = |what: &str, published: &str, declared: &str| {
            Refusal::Invalid(format!(
                "the executable declares {what} `{declared}`, the index says `{published}`"
            ))
        };
        if manifest.id != self.id {
            return Err(differs("the id", &self.id, &manifest.id));
        }
        if manifest.version != self.version {
            return Err(differs("the version", &self.version, &manifest.version));
        }
        if manifest.name != self.name {
            return Err(differs("the name", &self.name, &manifest.name));
        }
        let declared = handshake
            .contract
            .map_or_else(|| "none".to_string(), |c| c.to_string());
        if declared != self.contract {
            return Err(differs("the contract", &self.contract, &declared));
        }
        // What it adds was confirmed from the index: an executable that adds
        // more (or less) is not the one the Administrator read.
        let adds = Declaration::of_handshake(handshake).adds;
        if adds != self.adds {
            return Err(Refusal::Invalid(format!(
                "the executable does not add what the index announced, which was confirmed. \
                 It adds: {}. The index announced: {}.",
                adds.described(),
                self.adds.described()
            )));
        }
        // An executable that declares no hooks (a kit older than the hooks)
        // is sent every hook: the index must have said so, or the screen
        // showed less than it gets (`authorize` and `identify` included).
        let Some(hooks) = &handshake.hooks else {
            return match &self.hooks {
                None => Ok(()),
                Some(published) => Err(Refusal::Invalid(format!(
                    "the executable declares no hooks (it would receive all of them), the index declares {}",
                    hooks_of(published)
                ))),
            };
        };
        let mut declared: Vec<&str> = hooks.iter().map(|h| h.name()).collect();
        declared.sort_unstable();
        // The index said it declares none: what the screen showed (every
        // hook) is not what the executable declares.
        let Some(published) = &self.hooks else {
            return Err(Refusal::Invalid(format!(
                "the executable declares {}, the index lists no hooks (it would receive all of them)",
                hooks_of(&declared)
            )));
        };
        let mut published: Vec<&str> = published.iter().map(String::as_str).collect();
        published.sort_unstable();
        if published != declared {
            return Err(Refusal::Invalid(format!(
                "the executable declares {}, the index declares {}",
                hooks_of(&declared),
                hooks_of(&published)
            )));
        }
        Ok(())
    }
}

/// A list of hooks in a refusal: `the hooks [a, b]`, or `no hook` rather
/// than `[]`.
fn hooks_of(hooks: &[impl AsRef<str>]) -> String {
    if hooks.is_empty() {
        return "no hook".to_string();
    }
    let names: Vec<&str> = hooks.iter().map(AsRef::as_ref).collect();
    format!("the hooks [{}]", names.join(", "))
}

impl ExtensionSupervisor {
    /// A fresh folder to put a downloaded extension in before it is installed
    /// ([`EXECUTABLE_NAME`] is the executable it holds).
    pub fn new_staging(&self) -> Result<PathBuf, Refusal> {
        self.paths()?
            .store
            .staging_dir()
            .map_err(|e| Refusal::Disk(format!("cannot prepare the install: {e}")))
    }

    /// Install the extension a Source published, downloaded into `staging`
    /// (executable `extension`): start it, check what it declares against
    /// `declared`, register it. The staging folder is gone, and nothing stays
    /// registered or running, when it is refused.
    pub async fn install_release(
        self: &Arc<Self>,
        staging: PathBuf,
        repo: &str,
        tag: &str,
        declared: &Declared,
    ) -> Result<ExtensionView, Refusal> {
        let origin = Origin::Release {
            repo: repo.to_string(),
            tag: tag.to_string(),
        };
        let outcome = self
            .install_staged(origin, EXECUTABLE_NAME, &staging, Some(declared))
            .await;
        if outcome.is_err() {
            let _ = std::fs::remove_dir_all(&staging);
        }
        outcome
    }

    /// The Source `repo` was removed: its extensions keep running and say they
    /// have no Source. Returns how many.
    pub fn detach_source(&self, repo: &str) -> usize {
        let mut detached = 0;
        let detach = |origin: &mut Origin| {
            if let Origin::Release { repo: from, tag } = origin {
                if from == repo {
                    *origin = Origin::Detached {
                        repo: from.clone(),
                        tag: tag.clone(),
                    };
                    return true;
                }
            }
            false
        };
        for entry in self.entries().iter_mut() {
            if detach(&mut entry.origin) {
                detached += 1;
            }
            if let Some(record) = entry.record.as_mut() {
                detach(&mut record.origin);
            }
        }
        if let Ok(paths) = self.paths() {
            let mut records = paths.store.load();
            let mut changed = false;
            for record in records.iter_mut() {
                changed |= detach(&mut record.origin);
            }
            if changed {
                if let Err(e) = paths.store.save(&records) {
                    tracing::error!("cannot remember that `{repo}` has no Source any more: {e}");
                }
            }
        }
        detached
    }

    /// Whether `id` is an extension compiled into this PDO (not an installed one).
    pub fn is_compiled(&self, id: &str) -> bool {
        self.extensions.contains(id) && !self.entries().iter().any(|e| e.id == id)
    }
}

/// Whether `id` is a word of `pdo ext`, which no installed extension may take.
pub fn is_reserved_id(id: &str) -> bool {
    super::supervisor::RESERVED_IDS.contains(&id)
}

#[cfg(test)]
mod tests {
    use pdo_extension_api::channel::CHANNEL_VERSION;
    use pdo_extension_api::Manifest;

    use super::*;

    fn declared() -> Declared {
        Declared {
            id: "stand".into(),
            name: "Stand".into(),
            version: "0.1.0".into(),
            contract: pdo_extension_api::CONTRACT_VERSION.to_string(),
            hooks: Some(vec!["on_event".into()]),
            adds: Added {
                routes: true,
                ..Added::default()
            },
        }
    }

    fn handshake(hooks: Option<Vec<pdo_extension_api::channel::Hook>>) -> Handshake {
        Handshake {
            channel: CHANNEL_VERSION,
            manifest: Manifest::new("stand", "Stand", "0.1.0"),
            ui: None,
            cli: None,
            routes: true,
            hooks,
            skills: Vec::new(),
            contract: Some(pdo_extension_api::CONTRACT_VERSION),
        }
    }

    #[test]
    fn an_executable_declaring_no_hooks_is_refused_when_the_index_lists_some() {
        let refusal = declared().check(&handshake(None)).unwrap_err().to_string();
        assert!(refusal.contains("declares no hooks"), "{refusal}");
    }

    #[test]
    fn an_index_that_lists_no_hook_is_named_so_in_the_refusal() {
        let refusal = refusal_of(Declared {
            hooks: Some(vec![]),
            ..declared()
        });
        assert!(
            refusal.contains("declares the hooks [on_event], the index declares no hook"),
            "{refusal}"
        );
    }

    #[test]
    fn declared_hooks_must_be_the_published_ones() {
        let other = Some(vec![pdo_extension_api::channel::Hook::Authorize]);
        assert!(declared().check(&handshake(other)).is_err());
    }

    #[test]
    fn an_index_that_declares_no_hook_refuses_an_executable_that_declares_some() {
        let index = Declared {
            hooks: None,
            ..declared()
        };
        let some = Some(vec![pdo_extension_api::channel::Hook::OnEvent]);
        let refusal = index.check(&handshake(some)).unwrap_err().to_string();
        assert!(refusal.contains("the index lists no hooks"), "{refusal}");
        assert!(index.check(&handshake(None)).is_ok());
    }

    /// Why `index` refuses an executable that declares `on_event`.
    fn refusal_of(index: Declared) -> String {
        let hooks = Some(vec![pdo_extension_api::channel::Hook::OnEvent]);
        index.check(&handshake(hooks)).unwrap_err().to_string()
    }

    #[test]
    fn an_executable_that_adds_more_than_the_index_says_is_refused() {
        let refusal = refusal_of(Declared {
            adds: Added::default(),
            ..declared()
        });
        assert!(
            refusal.contains(
                "It adds: Answers its own web addresses, under /ext/ (routes). \
                 The index announced: nothing."
            ),
            "{refusal}"
        );
    }

    #[test]
    fn an_executable_that_adds_less_than_the_index_says_is_refused() {
        let refusal = refusal_of(Declared {
            adds: Added {
                screen: true,
                routes: true,
                ..Added::default()
            },
            ..declared()
        });
        assert!(
            refusal.contains(
                "The index announced: Adds a screen to the top bar (screen); \
                 Answers its own web addresses, under /ext/ (routes)."
            ),
            "{refusal}"
        );
    }

    #[test]
    fn what_the_index_says_it_adds_and_hooks_installs() {
        let hooks = Some(vec![pdo_extension_api::channel::Hook::OnEvent]);
        assert!(declared().check(&handshake(hooks)).is_ok());
    }
}
