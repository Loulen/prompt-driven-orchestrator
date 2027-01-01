//! What an Agent de support reads besides its prompt: the skills PDO manages,
//! delivered into its folder at each launch, and the core's code at the
//! instance's tag, cloned at the first demand on the machine it runs on, then
//! reused, never for a version without a public tag.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use pdo_harness::domain::agent_choice::AgentChoice;
use pdo_kernel::{Actor, ResourceKind, Verb};
use pdo_session::application::ports::BoxFuture;
use pdo_session::application::support::{
    ChoiceRefusal, CoreRepository, CoreSourceAt, ResolvedAgent, Support, SupportAgents,
    SupportError, SupportSkills, SupportSources, SOURCE,
};
use pdo_session::domain::names::support_session_name_of;
use pdo_session::domain::support_sources::{CoreCheckout, CoreSourceRefusal};

use crate::fake_support::Around;
use crate::fakes::Host;

/// Every choice runs claude.
struct Claude;

impl SupportAgents for Claude {
    fn resolve<'a>(
        &'a self,
        _choice: &'a AgentChoice,
    ) -> BoxFuture<'a, Result<ResolvedAgent, ChoiceRefusal>> {
        Box::pin(async move {
            Ok(ResolvedAgent {
                harness: pdo_harness::registry::claude(),
                model: None,
                effort: None,
                label: "Custom".into(),
            })
        })
    }

    fn installed(&self, _harness: &pdo_harness::registry::HarnessDescriptor) -> bool {
        true
    }
}

/// Writes one `SKILL.md` per name into the folder it is given, and remembers
/// the folders.
#[derive(Default)]
struct Skills {
    names: Vec<String>,
    folders: Mutex<Vec<PathBuf>>,
    fail: bool,
}

impl SupportSkills for Skills {
    fn deliver<'a>(&'a self, dir: &'a Path) -> BoxFuture<'a, Result<Vec<String>, String>> {
        Box::pin(async move {
            if self.fail {
                return Err("disk full".into());
            }
            self.folders.lock().unwrap().push(dir.to_path_buf());
            for name in &self.names {
                let skill = dir.join(".agents/skills").join(name);
                std::fs::create_dir_all(&skill).unwrap();
                std::fs::write(skill.join("SKILL.md"), name).unwrap();
            }
            Ok(self.names.clone())
        })
    }
}

/// A repository that has the tags it was given (or cannot be asked), and
/// clones by writing `.git` and a `README.md` in the folder; counts both.
#[derive(Default)]
struct Repository {
    tags: Vec<String>,
    unreachable: bool,
    asked: AtomicUsize,
    clones: AtomicUsize,
}

impl CoreRepository for Repository {
    fn url(&self) -> String {
        "https://forge.test/core.git".into()
    }

    fn has_tag<'a>(&'a self, tag: &'a str) -> BoxFuture<'a, Result<bool, String>> {
        Box::pin(async move {
            self.asked.fetch_add(1, Ordering::SeqCst);
            if self.unreachable {
                return Err("offline".into());
            }
            Ok(self.tags.iter().any(|t| t == tag))
        })
    }

    fn clone_at<'a>(&'a self, tag: &'a str, dest: &'a Path) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.clones.fetch_add(1, Ordering::SeqCst);
            std::fs::create_dir_all(dest.join(".git")).unwrap();
            std::fs::write(dest.join("README.md"), tag).unwrap();
            Ok(())
        })
    }
}

fn custom() -> AgentChoice {
    AgentChoice::Custom {
        harness: "claude".into(),
        model: None,
        effort: None,
    }
}

fn alice() -> Actor {
    Actor::Identified {
        namespace: "test".into(),
        id: "alice".into(),
    }
}

struct Fixture {
    around: Around,
    folder: PathBuf,
    skills: Arc<Skills>,
    repository: Arc<Repository>,
    support: Support,
}

impl Fixture {
    fn new(host: Arc<Host>, skills: Skills, repository: Repository) -> Self {
        let around = Around::new(host);
        let skills = Arc::new(skills);
        let repository = Arc::new(repository);
        let support = around
            .support(Arc::new(Claude))
            .with_sources(Arc::new(SupportSources::new(
                skills.clone(),
                repository.clone(),
                around.root.path().join("core-source"),
                "2.80.4",
            )));
        Self {
            folder: around.root.path().join("work"),
            around,
            skills,
            repository,
            support,
        }
    }

    /// What its agent reads, on this machine.
    async fn instructions(&self) -> String {
        self.support
            .instructions(&self.folder, false)
            .await
            .unwrap()
    }

    /// The clone on this machine.
    async fn checkout(&self) -> CoreCheckout {
        match self.support.core_source(&alice()).await.unwrap() {
            CoreSourceAt::Here(checkout) => checkout,
            elsewhere => panic!("{elsewhere:?}"),
        }
    }

    async fn open(&self) {
        self.support
            .open(&alice(), &custom(), None, false)
            .await
            .unwrap();
    }

    fn cache(&self) -> PathBuf {
        self.around.root.path().join("core-source/v2.80.4")
    }
}

fn published() -> Repository {
    Repository {
        tags: vec!["v2.80.4".into()],
        ..Repository::default()
    }
}

fn skills(names: &[&str]) -> Skills {
    Skills {
        names: names.iter().map(|n| n.to_string()).collect(),
        ..Skills::default()
    }
}

#[tokio::test]
async fn the_folder_receives_the_skills_and_the_instructions_name_them_and_the_core_code() {
    let f = Fixture::new(
        Host::allowing(),
        skills(&["pdo-orchestrate", "test-cli"]),
        published(),
    );

    let instructions = f.instructions().await;
    assert_eq!(*f.skills.folders.lock().unwrap(), vec![f.folder.clone()]);
    assert!(f.folder.join(".agents/skills/test-cli/SKILL.md").is_file());
    assert!(
        instructions.contains("pdo help"),
        "the prompt: {instructions}"
    );
    assert!(
        instructions.contains("`pdo-orchestrate`, `test-cli`"),
        "{instructions}"
    );
    assert!(instructions.contains("tag `v2.80.4`"), "{instructions}");
    assert!(
        instructions.contains("`pdo support source`"),
        "{instructions}"
    );
    assert_eq!(
        f.repository.clones.load(Ordering::SeqCst),
        0,
        "its launch clones nothing"
    );

    // Launched again: the tag is not asked again.
    f.instructions().await;
    assert_eq!(f.repository.asked.load(Ordering::SeqCst), 1);
    assert_eq!(f.skills.folders.lock().unwrap().len(), 2, "delivered again");
}

#[tokio::test]
async fn the_core_code_is_cloned_at_the_first_demand_then_reused() {
    let f = Fixture::new(Host::allowing(), Skills::default(), published());
    let checkout = f.checkout().await;
    assert_eq!(checkout.tag, "v2.80.4");
    assert_eq!(checkout.dir, f.cache());
    assert_eq!(
        std::fs::read_to_string(f.cache().join("README.md")).unwrap(),
        "v2.80.4"
    );
    assert_eq!(f.checkout().await, checkout);
    assert_eq!(f.repository.clones.load(Ordering::SeqCst), 1, "reused");

    // The Operation `session` × `source` on the agent's session.
    let asked = f.around.host.asked();
    assert_eq!(asked[0].resource, ResourceKind::Session);
    assert_eq!(asked[0].verb, Verb::Action(SOURCE.into()));
    assert_eq!(
        asked[0].target.as_deref(),
        Some(support_session_name_of(&alice()).as_str())
    );

    // An agent opened now is told where the clone is.
    let instructions = f.instructions().await;
    assert!(
        instructions.contains(&format!("cloned in `{}`", f.cache().display())),
        "{instructions}"
    );
}

#[tokio::test]
async fn a_version_without_a_public_tag_is_never_cloned_and_the_instructions_say_so() {
    let f = Fixture::new(Host::allowing(), Skills::default(), Repository::default());
    let instructions = f.instructions().await;
    assert!(
        instructions.contains("no public tag (`v2.80.4`)"),
        "{instructions}"
    );
    assert!(
        !instructions.contains("pdo support source"),
        "{instructions}"
    );

    let refused = f.support.core_source(&alice()).await;
    assert_eq!(
        refused,
        Err(SupportError::CoreSource(CoreSourceRefusal::NoPublicTag {
            tag: "v2.80.4".into()
        }))
    );
    assert_eq!(f.repository.clones.load(Ordering::SeqCst), 0, "no attempt");
    assert!(!f.cache().exists());
}

#[tokio::test]
async fn a_repository_that_cannot_be_asked_is_asked_again_on_the_demand_for_the_code() {
    let f = Fixture::new(
        Host::allowing(),
        Skills::default(),
        Repository {
            unreachable: true,
            ..Repository::default()
        },
    );
    let instructions = f.instructions().await;
    assert!(
        instructions.contains("could not be checked (offline)"),
        "{instructions}"
    );
    // The next launch does not wait for the repository again...
    f.instructions().await;
    assert_eq!(f.repository.asked.load(Ordering::SeqCst), 1);
    // ... the demand for the code asks again.
    let refused = f.support.core_source(&alice()).await;
    assert!(
        matches!(
            refused,
            Err(SupportError::CoreSource(
                CoreSourceRefusal::Unchecked { .. }
            ))
        ),
        "{refused:?}"
    );
    assert_eq!(f.repository.asked.load(Ordering::SeqCst), 2);
    assert_eq!(f.repository.clones.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn skills_that_cannot_be_written_refuse_the_launch() {
    let f = Fixture::new(
        Host::allowing(),
        Skills {
            fail: true,
            ..Skills::default()
        },
        published(),
    );
    let refused = f.support.instructions(&f.folder, false).await;
    assert!(
        matches!(refused, Err(ref why) if why.contains("disk full")),
        "{refused:?}"
    );
}

#[tokio::test]
async fn a_refusing_extension_gives_no_code() {
    let f = Fixture::new(Host::refusing(), Skills::default(), published());
    assert!(matches!(
        f.support.core_source(&alice()).await,
        Err(SupportError::Refused(_))
    ));
    assert_eq!(f.repository.asked.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn on_a_provided_runner_the_code_is_cloned_there_not_here() {
    let f = Fixture::new(Host::allowing(), skills(&["test-cli"]), published());
    *f.around.runs.runner.lock().unwrap() = Some("far-1".into());
    f.open().await;
    assert_eq!(
        f.support.core_source(&alice()).await,
        Ok(CoreSourceAt::Elsewhere {
            tag: "v2.80.4".into(),
            repository: "https://forge.test/core.git".into(),
        })
    );
    assert_eq!(f.repository.clones.load(Ordering::SeqCst), 0);

    // A clone of this machine is none of its folders.
    std::fs::create_dir_all(f.cache().join(".git")).unwrap();
    let away = f.support.instructions(&f.folder, true).await.unwrap();
    assert!(!away.contains(&f.cache().display().to_string()), "{away}");
    assert!(away.contains("`pdo support source`"), "{away}");
    assert!(away.contains("`test-cli`"), "{away}");
}

#[tokio::test]
async fn a_version_without_a_public_tag_gives_nothing_to_clone_elsewhere() {
    let f = Fixture::new(Host::allowing(), Skills::default(), Repository::default());
    *f.around.runs.runner.lock().unwrap() = Some("far-1".into());
    f.open().await;
    assert_eq!(
        f.support.core_source(&alice()).await,
        Err(SupportError::CoreSource(CoreSourceRefusal::NoPublicTag {
            tag: "v2.80.4".into()
        }))
    );
}
