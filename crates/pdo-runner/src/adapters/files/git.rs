//! The git moves of a cloned workspace across the link (CORE-388): push,
//! fetch, fast-forward, and the `git` call they share.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context};
use pdo_kernel::extension_host::{GitAddress, GitCredentials};
use pdo_workspace::adapters::git::addresses::{reached_by_url, remote_address};
use tracing::warn;

use crate::adapters::runner_mode::reference::redact;

/// `git -C dir <args>` with `env` added, its stdout trimmed, or its stderr,
/// in English: the daemon reads a refusal in it. An error names a repository
/// address by its host and path, without what it holds before its host.
pub fn git(dir: &Path, args: &[&str], env: &[(String, String)]) -> anyhow::Result<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .output()
        .with_context(|| format!("run git {}", shown_args(args)))?;
    if !out.status.success() {
        bail!(
            "git {} failed in {}: {}",
            shown_args(args),
            dir.display(),
            shown_output(String::from_utf8_lossy(&out.stderr).trim(), args)
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// `args` as an error shows them.
fn shown_args(args: &[&str]) -> String {
    let shown: Vec<_> = args.iter().map(|arg| shown(&redact(arg))).collect();
    shown.join(" ")
}

/// What git said when given `args`, as an error shows it: the addresses among
/// them first, whole, then any other it names.
fn shown_output(said: &str, args: &[&str]) -> String {
    let addresses = args.iter().filter(|arg| arg.contains("://"));
    let said = addresses.fold(said.to_string(), |said, arg| {
        said.replace(arg, &redact(arg))
    });
    shown(&said)
}

/// `text`, each address it names [redacted](redact).
fn shown(text: &str) -> String {
    let in_scheme = |c: char| c.is_ascii_alphanumeric() || "+-.".contains(c);
    let ends = |c: char| c.is_whitespace() || "'\"<>".contains(c);
    let (mut shown, mut rest) = (String::new(), text);
    while let Some(at) = rest.find("://") {
        let start = rest[..at].trim_end_matches(in_scheme).len();
        let end = rest[at..].find(ends).map_or(rest.len(), |end| at + end);
        shown.push_str(&rest[..start]);
        shown.push_str(&redact(&rest[start..end]));
        rest = &rest[end..];
    }
    shown + rest
}

/// Where the branch of a Run goes: the `origin` of its repository, as it is
/// pushed to. The daemon's git is given it by its URL, for a push as for a
/// fetch, and each goes where this machine's settings send that URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchAddress {
    /// The URL given to git when no variable comes with it: `origin`'s, this
    /// machine's settings applied.
    pub url: String,
    /// The address, and where a push to [`Self::url`] goes.
    pub push: GitAddress,
    /// The address, and where a fetch from [`Self::url`] goes.
    pub fetch: GitAddress,
    /// The address, and where a clone of it as written goes: a read, which no
    /// setting for pushes changes.
    pub clone: GitAddress,
}

impl BranchAddress {
    /// The address as the repository's configuration has it, the one a Runner
    /// is given.
    pub fn written(&self) -> &str {
        &self.push.written
    }

    /// The URL the daemon's git is given with `credentials`. With an
    /// extension's variables, the address as written, so that they may undo
    /// what the machine's settings make of it; without any, what those
    /// settings give, as ever.
    pub fn given_with(&self, credentials: &GitCredentials) -> &str {
        if credentials.env.is_empty() {
            &self.url
        } else {
            self.written()
        }
    }
}

/// The address `repo` pushes to: its `origin`'s.
pub fn push_address(repo: &Path) -> Option<BranchAddress> {
    let origin = remote_address(repo, "origin", true)?;
    let url = origin.reached().to_string();
    let (push, fetch) = match reached_by_url(repo, &url, &BTreeMap::new()) {
        Some(reached) => (
            origin.clone().rewritten_to(reached.push),
            origin.rewritten_to(reached.fetch),
        ),
        None => (origin.clone(), origin),
    };
    let clone = if url == push.written {
        fetch.clone()
    } else {
        clone_address(repo, &push.written)
    };
    Some(BranchAddress {
        url,
        push,
        fetch,
        clone,
    })
}

/// `written`, and where a clone of it goes with the settings `repo` is under.
fn clone_address(repo: &Path, written: &str) -> GitAddress {
    let address = GitAddress::new(written);
    match reached_by_url(repo, written, &BTreeMap::new()) {
        Some(reached) => address.rewritten_to(reached.fetch),
        None => address,
    }
}

/// Where a secondary repository is cloned from on the other end: its
/// `origin` when `sha` is known to be there, its own path otherwise (a Runner
/// on the same machine).
pub fn secondary_address(repo: &Path, sha: &str) -> GitAddress {
    if let Some(address) = push_address(repo) {
        let on_origin = git(repo, &["branch", "-r", "--contains", sha], &[])
            .map(|out| out.lines().any(|l| l.trim().starts_with("origin/")))
            .unwrap_or(false);
        if on_origin {
            return address.clone;
        }
    }
    clone_address(repo, &repo.to_string_lossy())
}

/// Push `branch` of `worktree` to `url`.
pub fn push_branch(
    worktree: &Path,
    url: &str,
    branch: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    git(worktree, &["push", "--quiet", url, &refspec], env).map(|_| ())
}

/// Delete `branch` from `url`, pushing from `repo`.
pub fn delete_remote_branch(
    repo: &Path,
    url: &str,
    branch: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    let refspec = format!(":refs/heads/{branch}");
    git(repo, &["push", "--quiet", url, &refspec], env).map(|_| ())
}

/// Fetch `branch` from `url` and move `worktree` to it: a fast-forward, or
/// a hard reset when the two diverged (the Runner's branch is authoritative).
/// The commit the worktree is at.
pub fn follow_branch(
    worktree: &Path,
    url: &str,
    branch: &str,
    env: &[(String, String)],
) -> anyhow::Result<String> {
    git(
        worktree,
        &["fetch", "--quiet", url, &format!("refs/heads/{branch}")],
        env,
    )?;
    let fetched = git(worktree, &["rev-parse", "FETCH_HEAD"], &[])?;
    if git(worktree, &["merge", "--ff-only", "--quiet", &fetched], &[]).is_err() {
        warn!(
            "{} diverged from {} {branch}: reset to the Runner's {fetched}",
            worktree.display(),
            redact(url)
        );
        git(worktree, &["reset", "--hard", "--quiet", &fetched], &[])?;
    }
    Ok(fetched)
}

/// Fetch `branch` from `url` into the local branch of the same name of
/// `repo` (not checked out there).
pub fn fetch_branch(
    repo: &Path,
    url: &str,
    branch: &str,
    env: &[(String, String)],
) -> anyhow::Result<()> {
    let refspec = format!("+refs/heads/{branch}:refs/heads/{branch}");
    git(repo, &["fetch", "--quiet", url, &refspec], env).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    const WRITTEN: &str = "https://forge.test/app.git";

    /// A repository whose `origin` is [`WRITTEN`], with these settings.
    fn repo(settings: &[(&str, &str)]) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        git(tmp.path(), &["init", "--quiet"], &[]).unwrap();
        git(tmp.path(), &["remote", "add", "origin", WRITTEN], &[]).unwrap();
        for (key, value) in settings {
            git(tmp.path(), &["config", key, value], &[]).unwrap();
        }
        tmp
    }

    /// An address holding a user and a token before its host.
    const HOLDING: &str = "https://someone:t0ken@127.0.0.1:1/acme/app.git";

    fn failure(dir: &Path, args: &[&str]) -> String {
        let error = format!("{:#}", git(dir, args, &[]).unwrap_err());
        assert!(
            !error.contains("t0ken") && !error.contains("someone"),
            "{error}"
        );
        error
    }

    #[test]
    fn an_error_leaves_out_the_credentials_of_a_repository_address() {
        let tmp = repo(&[]);
        let error = failure(tmp.path(), &["push", "--quiet", HOLDING, "main"]);
        let error_of_fetch = failure(tmp.path(), &["fetch", "--quiet", HOLDING, "main"]);
        for error in [error, error_of_fetch] {
            assert!(
                error.contains("https://127.0.0.1:1/acme/app.git"),
                "{error}"
            );
        }
    }

    /// An address git reads in the settings is not in its arguments.
    #[test]
    fn an_error_leaves_out_the_credentials_of_an_address_only_git_names() {
        let rule = "url.https://someone:t0ken@127.0.0.1:1/.insteadOf";
        let tmp = repo(&[(rule, "https://forge.test/")]);
        let error = failure(tmp.path(), &["fetch", "--quiet", WRITTEN, "main"]);
        assert!(error.contains(WRITTEN), "{error}");
        assert!(error.contains("https://127.0.0.1:1/app.git"), "{error}");
    }

    #[test]
    fn an_error_leaves_out_the_credentials_when_git_does_not_launch() {
        let nul = ["fetch", HOLDING, "a\0b"];
        let error = failure(Path::new("."), &nul);
        assert!(error.starts_with("run git fetch https://127.0.0.1:1/acme/app.git"));
    }

    #[test]
    fn a_password_git_asks_for_is_asked_without_its_user() {
        let asked = "fatal: could not read Password for 'https://t0ken@forge.test': \
                     terminal prompts disabled";
        assert_eq!(
            shown_output(asked, &[]),
            "fatal: could not read Password for 'https://forge.test': terminal prompts disabled"
        );
        // A quote or a space in the address given: it is replaced whole.
        let odd = "https://a:it's a t0ken@forge.test/app.git";
        assert_eq!(
            shown_output(&format!("unable to access '{odd}/': refused"), &[odd]),
            "unable to access 'https://forge.test/app.git/': refused"
        );
        assert_eq!(shown("é://u:p@h/x and git@h:x"), "é://h/x and git@h:x");
    }

    fn rewritten(to: &str) -> GitAddress {
        GitAddress::new(WRITTEN).rewritten_to(to)
    }

    #[test]
    fn a_rewritten_origin_is_given_rewritten_unless_variables_come_with_it() {
        let tmp = repo(&[("url.git@forge.test:.insteadOf", "https://forge.test/")]);
        let address = push_address(tmp.path()).unwrap();
        let there = rewritten("git@forge.test:app.git");
        assert_eq!((&address.push, &address.fetch), (&there, &there));
        let hinted = GitCredentials::daemon().with_hint(Some("Store a token.".into()));
        assert_eq!(address.given_with(&hinted), "git@forge.test:app.git");
        let env = [("GIT_CONFIG_COUNT".to_string(), "0".to_string())].into();
        let provided = GitCredentials::provided(env, "Alice", None);
        assert_eq!(address.given_with(&provided), WRITTEN);
    }

    /// A machine that only rewrites pushes: a fetch of the written address
    /// would go elsewhere than where the Run's branch was pushed.
    #[test]
    fn a_branch_is_fetched_from_where_it_is_pushed() {
        let tmp = repo(&[("url.git@forge.test:.pushInsteadOf", "https://forge.test/")]);
        let address = push_address(tmp.path()).unwrap();
        assert_eq!(address.url, "git@forge.test:app.git");
        assert_eq!(address.fetch, rewritten("git@forge.test:app.git"));
        assert_eq!(address.push, address.fetch);
    }

    /// A clone is a read of the written address: a machine that only rewrites
    /// pushes leaves it alone, one that rewrites reads sends it there.
    #[test]
    fn a_clone_says_where_a_read_of_the_written_address_goes() {
        let pushes = ("url.git@forge.test:.pushInsteadOf", "https://forge.test/");
        let reads = ("url.https://mirror.test/.insteadOf", "https://forge.test/");
        let there = rewritten("https://mirror.test/app.git");
        for (settings, clone) in [
            (vec![pushes], GitAddress::new(WRITTEN)),
            (vec![reads], there.clone()),
            (vec![pushes, reads], there),
        ] {
            let tmp = repo(&settings);
            assert_eq!(push_address(tmp.path()).unwrap().clone, clone);
            // A secondary repository, whose commit is on its origin.
            let dir = tmp.path();
            let id = ["-c", "user.name=a", "-c", "user.email=a@b"];
            let commit = [&id[..], &["commit", "--allow-empty", "-qm", "x"]].concat();
            git(dir, &commit, &[]).unwrap();
            let sha = git(dir, &["rev-parse", "HEAD"], &[]).unwrap();
            git(dir, &["update-ref", "refs/remotes/origin/main", &sha], &[]).unwrap();
            assert_eq!(secondary_address(dir, &sha), clone);
        }
    }

    /// git spares a remote's own `pushurl` its `pushInsteadOf`, but not a URL
    /// it is given: the push goes there, the fetch does not.
    #[test]
    fn a_push_to_a_pushurl_says_where_it_really_goes() {
        let tmp = repo(&[("remote.origin.pushurl", WRITTEN)]);
        let mirror = tmp.path().join("mirror/");
        git(
            tmp.path(),
            &["init", "--quiet", "--bare", "mirror/app.git"],
            &[],
        )
        .unwrap();
        let rule = format!("url.{}.pushInsteadOf", mirror.display());
        git(tmp.path(), &["config", &rule, "https://forge.test/"], &[]).unwrap();

        let address = push_address(tmp.path()).unwrap();
        assert_eq!(address.url, WRITTEN);
        assert_eq!(address.fetch, GitAddress::new(WRITTEN));
        let there = mirror.join("app.git");
        assert_eq!(address.push, rewritten(&there.to_string_lossy()));

        let commit = [
            "-c",
            "user.name=a",
            "-c",
            "user.email=a@b",
            "commit",
            "--allow-empty",
            "-qm",
            "x",
        ];
        git(tmp.path(), &["checkout", "-qb", "b"], &[]).unwrap();
        git(tmp.path(), &commit, &[]).unwrap();
        push_branch(tmp.path(), &address.url, "b", &[]).unwrap();
        git(&there, &["rev-parse", "refs/heads/b"], &[]).unwrap();
    }
}
