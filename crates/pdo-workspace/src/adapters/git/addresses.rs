//! The addresses of the remotes a git operation reaches: as they are written,
//! and as the git settings of this machine rewrite them (`insteadOf`,
//! `pushInsteadOf`). Nothing here talks to a remote.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use pdo_kernel::extension_host::GitAddress;

/// What `git <args>` prints in `dir` with `env` added; `None` when it fails.
fn said(dir: &Path, args: &[&str], env: &BTreeMap<String, String>) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .envs(env)
        .current_dir(dir)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    output.status.success().then_some(text)
}

/// The address the remote `name` of `repo` is fetched from, or pushed to;
/// `None` when git knows none.
pub fn remote_address(repo: &Path, name: &str, push: bool) -> Option<GitAddress> {
    let effective = reached_with(repo, name, push, &BTreeMap::new())?;
    let written = push
        .then(|| written(repo, name, "pushurl"))
        .flatten()
        .or_else(|| written(repo, name, "url"))
        // A remote outside the configuration (`.git/remotes/`).
        .unwrap_or_else(|| effective.clone());
    Some(GitAddress::new(written).rewritten_to(effective))
}

/// Where git goes for the remote `name` of `repo` once `env` is in its
/// environment: the settings an extension gives may undo a rewriting.
pub fn reached_with(
    repo: &Path,
    name: &str,
    push: bool,
    env: &BTreeMap<String, String>,
) -> Option<String> {
    let mut args = vec!["remote", "get-url"];
    if push {
        args.push("--push");
    }
    args.push(name);
    let url = said(repo, &args, env)?.trim().to_string();
    (!url.is_empty()).then_some(url)
}

/// Where git goes when it is given a URL itself, no remote's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReachedByUrl {
    /// `git fetch <url>`.
    pub fetch: String,
    /// `git push <url>`.
    pub push: String,
}

/// Where git goes from `repo` for `url`, given by itself with `env` in its
/// environment. A push by URL may go elsewhere than a push to the remote that
/// has this `pushurl`: git spares the latter `pushInsteadOf`, not the former.
pub fn reached_by_url(
    repo: &Path,
    url: &str,
    env: &BTreeMap<String, String>,
) -> Option<ReachedByUrl> {
    // A remote of this command alone, with no `pushurl`: git resolves it as
    // it does a URL.
    const PROBE: &str = "pdo-by-url";
    let setting = format!("remote.{PROBE}.url={url}");
    let listed = said(repo, &["-c", &setting, "remote", "-v"], env)?;
    let of = |way: &str| {
        listed
            .lines()
            .filter_map(|line| line.strip_prefix(PROBE)?.strip_prefix('\t'))
            .find_map(|line| line.strip_suffix(way))
            .map(str::to_string)
    };
    Some(ReachedByUrl {
        fetch: of(" (fetch)")?,
        push: of(" (push)")?,
    })
}

/// The first `remote.<name>.<key>` of `repo`, the one git uses when there are
/// several.
fn written(repo: &Path, name: &str, key: &str) -> Option<String> {
    let key = format!("remote.{name}.{key}");
    let values = said(repo, &["config", "-z", "--get-all", &key], &BTreeMap::new())?;
    let first = values.split('\0').next()?.trim();
    (!first.is_empty()).then(|| first.to_string())
}

/// `url`, given by itself (typed by a person, a submodule's), as this machine
/// rewrites it.
pub fn address_of(url: &str) -> GitAddress {
    address_with(url, &BTreeMap::new())
}

/// [`address_of`], with `env` in git's environment.
pub fn address_with(url: &str, env: &BTreeMap<String, String>) -> GitAddress {
    let address = GitAddress::new(url);
    // Out of any repository, whose own settings a clone does not read.
    let root = Path::new("/");
    match said(root, &["ls-remote", "--get-url", "--", url], env) {
        Some(effective) if !effective.trim().is_empty() => address.rewritten_to(effective.trim()),
        _ => address,
    }
}

/// The addresses of the submodules checked out in `repo`: a fetch of its
/// remotes fetches them too when they moved, with the same environment.
pub fn submodule_addresses(repo: &Path) -> Vec<GitAddress> {
    let args = ["config", "-z", "--get-regexp", r"^submodule\..*\.url$"];
    said(repo, &args, &BTreeMap::new())
        .unwrap_or_default()
        .split('\0')
        .filter_map(|entry| entry.split_once('\n'))
        .map(|(_, url)| address_of(url))
        .collect()
}
