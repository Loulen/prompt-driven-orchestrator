//! The address of a remote as it is written, beside the one the git settings
//! of the machine rewrite it into. The settings are written in the
//! repository's own configuration, or given in git's environment: never the
//! machine's `~/.gitconfig`.

use std::collections::BTreeMap;

use pdo_kernel::extension_host::GitAddress;
use pdo_workspace::adapters::git::addresses::{
    address_with, reached_with, remote_address, submodule_addresses,
};

use crate::common::{init_test_repo, run_git};

const WRITTEN: &str = "git@forge.test:acme/app.git";

/// A repository whose `origin` is [`WRITTEN`], with these settings.
fn repo(settings: &[(&str, &str)]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    init_test_repo(tmp.path());
    run_git(tmp.path(), &["remote", "add", "origin", WRITTEN]);
    for (key, value) in settings {
        run_git(tmp.path(), &["config", "--add", key, value]);
    }
    tmp
}

/// `settings` in git's environment.
fn env(settings: &[(&str, &str)]) -> BTreeMap<String, String> {
    let mut env = BTreeMap::from([("GIT_CONFIG_COUNT".into(), settings.len().to_string())]);
    for (n, (key, value)) in settings.iter().enumerate() {
        env.insert(format!("GIT_CONFIG_KEY_{n}"), key.to_string());
        env.insert(format!("GIT_CONFIG_VALUE_{n}"), value.to_string());
    }
    env
}

#[test]
fn an_address_nothing_rewrites_is_the_written_one() {
    let repo = repo(&[]);
    for push in [false, true] {
        let address = remote_address(repo.path(), "origin", push);
        assert_eq!(address, Some(GitAddress::new(WRITTEN)));
    }
    assert_eq!(remote_address(repo.path(), "absent", false), None);
}

#[test]
fn a_rewriting_to_another_host_and_protocol_keeps_the_written_address() {
    let repo = repo(&[("url.https://mirror.test/.insteadOf", "git@forge.test:")]);
    let expected = GitAddress::new(WRITTEN).rewritten_to("https://mirror.test/acme/app.git");
    for push in [false, true] {
        assert_eq!(
            remote_address(repo.path(), "origin", push),
            Some(expected.clone())
        );
    }
}

#[test]
fn a_push_has_its_own_address() {
    let rewritten = repo(&[("url.https://push.test/.pushInsteadOf", "git@forge.test:")]);
    assert_eq!(
        remote_address(rewritten.path(), "origin", false),
        Some(GitAddress::new(WRITTEN))
    );
    assert_eq!(
        remote_address(rewritten.path(), "origin", true),
        Some(GitAddress::new(WRITTEN).rewritten_to("https://push.test/acme/app.git"))
    );
    let own = repo(&[("remote.origin.pushurl", "https://own.test/app.git")]);
    assert_eq!(
        remote_address(own.path(), "origin", true),
        Some(GitAddress::new("https://own.test/app.git"))
    );
}

#[test]
fn of_several_addresses_the_first_is_the_one_git_uses() {
    let repo = repo(&[("remote.origin.url", "https://second.test/app.git")]);
    assert_eq!(
        remote_address(repo.path(), "origin", false),
        Some(GitAddress::new(WRITTEN))
    );
}

#[test]
fn variables_undo_a_rewriting() {
    let repo = repo(&[("url.https://mirror.test/.insteadOf", "git@forge.test:")]);
    let undone = env(&[(&format!("url.{WRITTEN}.insteadOf"), WRITTEN)]);
    let reached = |env| reached_with(repo.path(), "origin", false, env);
    assert_eq!(reached(&undone).as_deref(), Some(WRITTEN));
    assert_eq!(
        reached(&BTreeMap::new()).as_deref(),
        Some("https://mirror.test/acme/app.git")
    );
}

#[test]
fn an_address_given_by_itself_is_rewritten_as_git_would() {
    let url = "https://typed.test/acme/app.git";
    let settings = env(&[(
        "url.ssh://git@mirror.test/.insteadOf",
        "https://typed.test/",
    )]);
    assert_eq!(
        address_with(url, &settings),
        GitAddress::new(url).rewritten_to("ssh://git@mirror.test/acme/app.git")
    );
    assert_eq!(address_with(url, &BTreeMap::new()), GitAddress::new(url));
}

#[test]
fn the_submodules_checked_out_are_listed() {
    let none = repo(&[]);
    assert_eq!(submodule_addresses(none.path()), vec![]);
    let two = repo(&[
        ("submodule.libs/a b.url", "https://sub.test/a.git"),
        ("submodule.c.d.url", "https://sub.test/c.git"),
        ("submodule.c.d.active", "true"),
    ]);
    assert_eq!(
        submodule_addresses(two.path()),
        ["https://sub.test/a.git", "https://sub.test/c.git"].map(GitAddress::new)
    );
}
