//! How a Source d'extensions is named: a GitHub repository (`owner/name`) or
//! the https address of an Index de Source hosted anywhere. The persisted and
//! displayed form of a Source is its canonical string: `owner/name`, or the
//! address.

use reqwest::Url;

/// A Source, as the Administrator named it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceAddress {
    /// `owner/name`: the index is read on the repository's default branch.
    Github(String),
    /// The address of the index file.
    Index(Url),
}

pub const NOT_HTTPS: &str = "Only https addresses: the index is read over https.";
pub const NOT_A_SOURCE: &str =
    "Give owner/name for a GitHub repository, or the https address of an index.";

/// Whether `url` names this very machine (`localhost`, a loopback address).
pub fn is_loopback(url: &Url) -> bool {
    url.host_str().is_some_and(|host| {
        host.eq_ignore_ascii_case("localhost")
            || host
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
    })
}

/// Whether `url` may be fetched: https, or http to this very machine when
/// `local` (the index itself was read on this machine: a fake Source in a test
/// or a demo, whose traffic never leaves it). An index read from elsewhere
/// cannot point the daemon at a plain-http service of its own machine.
pub fn is_fetchable(url: &Url, local: bool) -> bool {
    url.host_str().is_some()
        && match url.scheme() {
            "https" => true,
            "http" => local && is_loopback(url),
            _ => false,
        }
}

impl SourceAddress {
    /// Read what the Administrator typed: `owner/name`, the URL of a GitHub
    /// repository, or an https address. The error is the sentence to show.
    pub fn parse(input: &str) -> Result<Self, String> {
        let input = input.trim();
        if input.is_empty() || input.chars().any(char::is_whitespace) {
            return Err(NOT_A_SOURCE.to_string());
        }
        if let Some(repo) = github_repo(input) {
            return Ok(Self::Github(repo));
        }
        // GitHub, but not a repository (an owner alone, a page of a repository).
        if on_github(input).is_some() {
            return Err(NOT_A_SOURCE.to_string());
        }
        if let Some(rest) = input.split_once("://") {
            let scheme = rest.0.to_ascii_lowercase();
            if scheme != "https" && scheme != "http" {
                return Err(NOT_A_SOURCE.to_string());
            }
            let mut url = Url::parse(input).map_err(|_| NOT_A_SOURCE.to_string())?;
            if !is_fetchable(&url, true) {
                return Err(if scheme == "http" {
                    NOT_HTTPS.to_string()
                } else {
                    NOT_A_SOURCE.to_string()
                });
            }
            if !url.username().is_empty() || url.password().is_some() {
                return Err(
                    "An address carries no user name or password: give the token apart."
                        .to_string(),
                );
            }
            url.set_fragment(None);
            return Ok(Self::Index(url));
        }
        Err(NOT_A_SOURCE.to_string())
    }

    /// The Source as it was persisted (`owner/name`, or an address).
    pub fn from_stored(stored: &str) -> Option<Self> {
        if let Ok(url) = Url::parse(stored) {
            return is_fetchable(&url, true).then_some(Self::Index(url));
        }
        github_repo(stored).map(Self::Github)
    }

    /// The canonical string: what is stored, shown and used in the API.
    pub fn canonical(&self) -> String {
        match self {
            Self::Github(repo) => repo.clone(),
            Self::Index(url) => url.to_string(),
        }
    }
}

/// `owner/name` of the repository `input` names: `owner/name`,
/// `https://github.com/owner/name(.git)` or `github.com/owner/name`.
fn github_repo(input: &str) -> Option<String> {
    let trimmed = input.trim_end_matches('/');
    // An address that is not GitHub's is an index address, not a repository.
    let path = match on_github(trimmed) {
        Some(rest) => rest,
        None if trimmed.contains("://") => return None,
        None => trimmed,
    };
    let path = path.strip_suffix(".git").unwrap_or(path);
    let mut parts = path.split('/');
    let (Some(owner), Some(name), None) = (parts.next(), parts.next(), parts.next()) else {
        return None;
    };
    let valid = |part: &str, dots: bool| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || (dots && c == '.'))
    };
    (valid(owner, false) && valid(name, true) && name != "." && name != "..")
        .then(|| format!("{owner}/{name}"))
}

/// The path after `github.com/` when `input` is on GitHub (`https://` optional,
/// any case for the scheme and the host).
fn on_github(input: &str) -> Option<&str> {
    let lower = input.to_ascii_lowercase();
    let start = [
        "https://www.github.com/",
        "https://github.com/",
        "www.github.com/",
        "github.com/",
    ]
    .iter()
    .find(|prefix| lower.starts_with(*prefix))?
    .len();
    Some(&input[start..])
}

/// Where a Source's own host stands: the token of a Source is presented to
/// requests whose host and port are the same as `index`'s, and to no other.
pub fn same_host(a: &Url, b: &Url) -> bool {
    a.host_str() == b.host_str() && a.port_or_known_default() == b.port_or_known_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repository_is_written_in_the_ways_people_copy_it() {
        for input in [
            "acme/tools",
            " acme/tools/ ",
            "https://github.com/acme/tools",
            "https://github.com/acme/tools.git",
            "github.com/acme/tools",
            "HTTPS://GitHub.com/acme/tools",
        ] {
            assert_eq!(
                SourceAddress::parse(input).unwrap(),
                SourceAddress::Github("acme/tools".into()),
                "{input}"
            );
        }
    }

    #[test]
    fn an_https_address_is_a_source_and_loses_its_fragment() {
        let parsed = SourceAddress::parse("https://mirror.example.org/pdo/index.json#top").unwrap();
        assert_eq!(
            parsed.canonical(),
            "https://mirror.example.org/pdo/index.json"
        );
        assert_eq!(
            SourceAddress::from_stored(&parsed.canonical()),
            Some(parsed)
        );
    }

    #[test]
    fn http_is_refused_with_its_own_sentence() {
        assert_eq!(
            SourceAddress::parse("http://mirror.example.org/index.json").unwrap_err(),
            NOT_HTTPS
        );
    }

    #[test]
    fn http_is_read_only_to_this_machine() {
        for ok in [
            "http://127.0.0.1:8080/index.json",
            "http://localhost/i.json",
            "http://[::1]:9/i.json",
        ] {
            assert!(SourceAddress::parse(ok).is_ok(), "{ok}");
        }
        assert!(SourceAddress::parse("http://192.168.1.4/index.json").is_err());
        let local = Url::parse("http://127.0.0.1:9/x").unwrap();
        assert!(is_fetchable(&local, true));
        assert!(!is_fetchable(&local, false), "an index read from elsewhere");
    }

    #[test]
    fn anything_else_is_refused_with_what_is_accepted() {
        for input in [
            "",
            "acme",
            "a/b/c",
            "a b/c",
            "../x",
            "a/..",
            "ftp://x.org/index.json",
            "https://user:pw@x.org/index.json",
            "https://",
            "https://github.com/acme",
            "https://github.com/acme/tools/tree/main",
        ] {
            assert!(SourceAddress::parse(input).is_err(), "{input}");
        }
        assert_eq!(SourceAddress::parse("acme").unwrap_err(), NOT_A_SOURCE);
    }

    #[test]
    fn a_host_is_the_same_with_its_port() {
        let a = Url::parse("https://a.org/x").unwrap();
        assert!(same_host(&a, &Url::parse("https://a.org/y/z").unwrap()));
        assert!(!same_host(&a, &Url::parse("https://b.org/x").unwrap()));
        assert!(!same_host(&a, &Url::parse("https://a.org:8443/x").unwrap()));
    }
}
