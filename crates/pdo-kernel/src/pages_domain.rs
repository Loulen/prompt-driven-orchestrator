//! The instance's « Pages domain »: the domain under which each mount de port
//! is served at its own origin, `<name>.<Pages domain>` (ADR draft « un mount
//! de port à sa propre origine »).
//!
//! It always has a value. The precedence is the usual `stored → env → default`
//! (ADR-0015); the default is derived from the effective Public URL,
//! [`default_pages_domain`]. PDO never checks the wildcard DNS record and
//! certificate the domain needs: the setting's help and `pdo page mount` say so.

/// The environment tier of the setting.
pub const PAGES_DOMAIN_ENV: &str = "PDO_PAGES_DOMAIN";

/// The canonical form of a Pages domain: a host name, lower-case, without a
/// trailing dot. `Ok(None)` for a blank value (the clear); `Err` with the
/// reason otherwise.
pub fn normalize(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let domain = trimmed.trim_end_matches('.').to_ascii_lowercase();
    if domain.is_empty() || !domain.split('.').all(is_dns_label) {
        return Err(format!(
            "pages_domain `{trimmed}` must be a domain only, like pages.example.net: \
             no scheme, port or path"
        ));
    }
    Ok(Some(domain))
}

/// Whether `label` is one DNS label: `[a-z0-9-]{1,63}`, no `-` at either end.
pub fn is_dns_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 63
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

/// The environment tier: [`PAGES_DOMAIN_ENV`], normalized; an invalid value is
/// ignored, with one warning per process.
pub fn env_pages_domain() -> Option<String> {
    static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let raw = std::env::var(PAGES_DOMAIN_ENV).ok()?;
    match normalize(&raw) {
        Ok(domain) => domain,
        Err(why) => {
            if !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                tracing::warn!("{PAGES_DOMAIN_ENV} ignored: {why}");
            }
            None
        }
    }
}

/// The scheme, host and port of a Public URL (`http(s)://host[:port]`).
fn parts(public_url: &str) -> (&str, &str, Option<&str>) {
    let (scheme, authority) = public_url.split_once("://").unwrap_or(("http", public_url));
    let authority = authority.split('/').next().unwrap_or_default();
    if let Some(rest) = authority.strip_prefix('[') {
        // An IPv6 literal: `[::1]:5172`.
        let (ip, after) = rest.split_once(']').unwrap_or((rest, ""));
        return (scheme, ip, after.strip_prefix(':'));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) => (scheme, host, Some(port)),
        None => (scheme, authority, None),
    }
}

/// The default tier: `pages.<host of the Public URL>`, `pages.localhost` for a
/// daemon reached on this machine (`localhost`, a loopback address).
pub fn default_pages_domain(public_url: &str) -> String {
    let (_, host, _) = parts(public_url);
    let host = host.to_ascii_lowercase();
    let loopback = host
        .parse::<std::net::IpAddr>()
        .is_ok_and(|ip| ip.to_canonical().is_loopback());
    if host.is_empty() || host == "localhost" || loopback {
        return "pages.localhost".to_string();
    }
    format!("pages.{host}")
}

/// `stored → env → default`. A stored value that no longer normalizes is
/// skipped.
pub fn resolve(stored: Option<&str>, env: Option<String>, public_url: &str) -> String {
    stored
        .and_then(|raw| normalize(raw).ok().flatten())
        .or(env)
        .unwrap_or_else(|| default_pages_domain(public_url))
}

/// The origin of the mount de port `name`: `<scheme>://<name>.<domain>`, with
/// the scheme and the port of the Public URL (the daemon answers the mount's
/// origin where it answers PDO's).
pub fn mount_origin(public_url: &str, pages_domain: &str, name: &str) -> String {
    let (scheme, _, port) = parts(public_url);
    match port {
        Some(port) => format!("{scheme}://{name}.{pages_domain}:{port}"),
        None => format!("{scheme}://{name}.{pages_domain}"),
    }
}

/// The label a request's `Host` names under `pages_domain`, the port ignored:
/// `Some("demo")` for `demo.pages.localhost:5172`. `None` when the host is no
/// sub-domain of the Pages domain: the request is PDO's. The label is returned
/// as written, lower-cased; whether it is a mount is the caller's question.
pub fn mount_label(host: &str, pages_domain: &str) -> Option<String> {
    let host = host.trim().trim_end_matches('.');
    let host = match host.strip_prefix('[') {
        Some(_) => return None,
        None => host.rsplit_once(':').map_or(host, |(name, port)| {
            if port.bytes().all(|b| b.is_ascii_digit()) {
                name
            } else {
                host
            }
        }),
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let label = host.strip_suffix(pages_domain)?.strip_suffix('.')?;
    (!label.is_empty()).then(|| label.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pages_domain_is_a_host_name_only() {
        assert_eq!(
            normalize(" Pages.Example.NET. ").unwrap(),
            Some("pages.example.net".into())
        );
        assert_eq!(normalize("").unwrap(), None);
        for raw in [
            "https://pages.example.net",
            "pages.example.net:443",
            "pages.example.net/x",
            "pages..example.net",
            "-pages.example.net",
            "pages_x.example.net",
            "*.pages.example.net",
        ] {
            let error = normalize(raw).expect_err(raw);
            assert!(error.contains("domain only"), "{error}");
        }
    }

    #[test]
    fn a_dns_label_has_no_dash_at_its_ends_and_63_bytes_at_most() {
        assert!(is_dns_label("demo-1"));
        assert!(is_dns_label(&"a".repeat(63)));
        assert!(!is_dns_label(&"a".repeat(64)));
        assert!(!is_dns_label(""));
        assert!(!is_dns_label("-demo"));
        assert!(!is_dns_label("demo-"));
        assert!(!is_dns_label("de_mo"));
        assert!(!is_dns_label("Demo"));
    }

    #[test]
    fn the_default_is_derived_from_the_public_url() {
        assert_eq!(
            default_pages_domain("https://pdo.example.net"),
            "pages.pdo.example.net"
        );
        assert_eq!(default_pages_domain("http://atelier:5272"), "pages.atelier");
        for local in [
            "http://localhost:5172",
            "http://127.0.0.1:5172",
            "http://[::1]:5172",
        ] {
            assert_eq!(default_pages_domain(local), "pages.localhost", "{local}");
        }
    }

    #[test]
    fn the_stored_tier_wins_over_the_environment_then_the_default() {
        let public = "https://pdo.example.net";
        let env = Some("env.example.net".to_string());
        assert_eq!(
            resolve(Some("Stored.net"), env.clone(), public),
            "stored.net"
        );
        assert_eq!(resolve(None, env.clone(), public), "env.example.net");
        assert_eq!(resolve(Some("bad/"), env, public), "env.example.net");
        assert_eq!(resolve(None, None, public), "pages.pdo.example.net");
    }

    #[test]
    fn a_mount_s_origin_takes_the_scheme_and_the_port_of_the_public_url() {
        assert_eq!(
            mount_origin("http://localhost:5172", "pages.localhost", "demo"),
            "http://demo.pages.localhost:5172"
        );
        assert_eq!(
            mount_origin("https://pdo.example.net", "pages.example.net", "demo"),
            "https://demo.pages.example.net"
        );
    }

    #[test]
    fn a_host_under_the_pages_domain_names_its_label() {
        let domain = "pages.localhost";
        assert_eq!(
            mount_label("demo.pages.localhost:5172", domain),
            Some("demo".into())
        );
        assert_eq!(
            mount_label("DEMO.Pages.Localhost", domain),
            Some("demo".into())
        );
        assert_eq!(
            mount_label("a.b.pages.localhost", domain),
            Some("a.b".into())
        );
        assert_eq!(mount_label("pages.localhost", domain), None);
        assert_eq!(mount_label("localhost:5172", domain), None);
        assert_eq!(mount_label("xpages.localhost", domain), None);
        assert_eq!(mount_label("[::1]:5172", domain), None);
    }
}
