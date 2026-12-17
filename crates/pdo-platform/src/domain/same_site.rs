//! The same-site guard of PDO's origin (ADR draft « un mount de port à sa
//! propre origine », point 6). A mount de port's origin is a sub-domain of the
//! Pages domain, same-site with PDO: a browser sends PDO's session cookie with
//! a request its script makes to PDO. So at PDO's origin a request that may
//! change something (neither GET, HEAD nor OPTIONS) and comes from another
//! site, or a neighbour one, is refused.
//!
//! A WebSocket upgrade is guarded too: a GET, but no browser applies CORS to
//! it, so a neighbour's script could open one with the person's session.
//!
//! The browser says where a request comes from in `Sec-Fetch-Site`; an older
//! one only in `Origin`. A request with neither (the CLI, an agent, a
//! webhook) is no browser's: it passes. An `Origin` that is PDO's own, or
//! one the operator trusts (`PDO_ALLOWED_WS_ORIGINS`), passes.

/// What a request says of where it comes from.
#[derive(Debug, Clone, Copy, Default)]
pub struct Provenance<'a> {
    pub method: &'a str,
    /// `Sec-Fetch-Site`.
    pub fetch_site: Option<&'a str>,
    /// `Origin`.
    pub origin: Option<&'a str>,
    /// Whether it asks for an upgrade (a WebSocket).
    pub upgrade: bool,
}

/// Whether the guard must ask PDO's origins to decide: a guarded request
/// with an `Origin`.
pub fn needs_origins(request: &Provenance<'_>) -> bool {
    guarded(request) && request.origin.is_some()
}

/// Whether the request is refused. `own` lists the origins that are PDO's
/// (its Public URL, the origin the request was sent to) or trusted by the
/// operator; only read when [`needs_origins`].
pub fn refused(request: &Provenance<'_>, own: &[String]) -> bool {
    if !guarded(request) {
        return false;
    }
    let origin = request.origin.map(|o| o.trim().trim_end_matches('/'));
    if let Some(origin) = origin {
        if own
            .iter()
            .any(|own| own.trim_end_matches('/').eq_ignore_ascii_case(origin))
        {
            return false;
        }
    }
    if let Some(site) = request.fetch_site {
        let site = site.trim().to_ascii_lowercase();
        return site == "same-site" || site == "cross-site";
    }
    origin.is_some()
}

/// A request the guard looks at: one that may change something (neither
/// GET, HEAD nor OPTIONS), or an upgrade.
fn guarded(request: &Provenance<'_>) -> bool {
    request.upgrade
        || !matches!(
            request.method.to_ascii_uppercase().as_str(),
            "GET" | "HEAD" | "OPTIONS"
        )
}

/// The origin (`scheme://host[:port]`) of a URL, its path dropped.
pub fn origin_of(url: &str) -> String {
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let authority = rest.split('/').next().unwrap_or_default();
            format!("{scheme}://{authority}")
        }
        None => url.split('/').next().unwrap_or_default().to_string(),
    }
}

/// Whether `origin` (an `Origin` header) is the one of `public_url`, the
/// instance's Public URL: PDO's own origin, wherever the operator serves it.
pub fn is_public_url_origin(origin: &str, public_url: &str) -> bool {
    let origin = origin.trim().trim_end_matches('/');
    !origin.is_empty()
        && origin_of(public_url.trim())
            .trim_end_matches('/')
            .eq_ignore_ascii_case(origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn from(
        method: &'static str,
        fetch_site: Option<&'static str>,
        origin: Option<&'static str>,
    ) -> Provenance<'static> {
        Provenance {
            method,
            fetch_site,
            origin,
            upgrade: false,
        }
    }

    const PDO: &str = "https://pdo.example.net";

    #[test]
    fn a_neighbour_or_foreign_site_may_not_change_anything() {
        let own = [PDO.to_string()];
        for site in ["same-site", "cross-site", "Cross-Site"] {
            assert!(refused(&from("POST", Some(site), None), &own), "{site}");
            assert!(
                refused(
                    &from("delete", Some(site), Some("https://a.pages.example.net")),
                    &own
                ),
                "{site}"
            );
        }
        for site in ["same-origin", "none"] {
            assert!(!refused(&from("PUT", Some(site), None), &own), "{site}");
        }
        for method in ["GET", "HEAD", "OPTIONS"] {
            assert!(!refused(&from(method, Some("cross-site"), None), &own));
        }
    }

    #[test]
    fn without_sec_fetch_site_the_origin_decides_and_no_header_passes() {
        let own = [PDO.to_string(), "http://localhost:5172".to_string()];
        let neighbour = from("POST", None, Some("https://app.pages.example.net"));
        assert!(needs_origins(&neighbour));
        assert!(refused(&neighbour, &own));
        assert!(refused(&from("POST", None, Some("null")), &own));
        assert!(!refused(
            &from("POST", None, Some("https://pdo.example.net/")),
            &own
        ));
        assert!(!refused(
            &from("PATCH", None, Some("http://localhost:5172")),
            &own
        ));
        let cli = from("POST", None, None);
        assert!(!needs_origins(&cli));
        assert!(!refused(&cli, &own));
        assert!(!needs_origins(&from("GET", None, Some("null"))));
    }

    #[test]
    fn an_upgrade_is_guarded_and_a_trusted_origin_passes() {
        let own = [PDO.to_string(), "https://ui.example.net".to_string()];
        let socket = |fetch_site, origin| Provenance {
            upgrade: true,
            ..from("GET", fetch_site, origin)
        };
        assert!(refused(
            &socket(Some("same-site"), Some("https://a.pages.example.net")),
            &own
        ));
        assert!(refused(
            &socket(None, Some("https://a.pages.example.net")),
            &own
        ));
        assert!(!refused(&socket(Some("same-origin"), Some(PDO)), &own));
        assert!(!refused(
            &socket(Some("same-site"), Some("https://ui.example.net")),
            &own
        ));
        assert!(!refused(&socket(None, None), &own), "the CLI's terminal");
    }

    #[test]
    fn the_origin_of_a_url_drops_its_path() {
        assert_eq!(origin_of("https://pdo.example.net/a/b"), PDO);
        assert_eq!(origin_of("http://localhost:5172"), "http://localhost:5172");
    }

    #[test]
    fn the_public_url_s_origin_is_pdo_s_own() {
        let url = "http://pdo.localhost:6591/";
        assert!(is_public_url_origin("http://pdo.localhost:6591", url));
        assert!(is_public_url_origin("HTTP://PDO.localhost:6591", url));
        assert!(!is_public_url_origin(
            "http://app.pages.pdo.localhost:6591",
            url
        ));
        assert!(!is_public_url_origin("https://pdo.localhost:6591", url));
        assert!(!is_public_url_origin("", url));
    }
}
