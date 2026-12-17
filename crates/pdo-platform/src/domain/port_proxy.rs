//! The pure rules of the proxy of a mount de port: which headers are the
//! connection's own and never cross it, how the app's framing headers are
//! replaced so only PDO may frame it, and what the error pages say. The bytes
//! of a body are never read nor rewritten.

/// The cookie of a mount's origin, PDO's own: never handed to the app.
pub const MOUNT_COOKIE: &str = "__pdo_mount";

/// The headers of one hop (RFC 9110 §7.6.1), dropped on the way in and out;
/// an upgrade sets its `Connection` and `Upgrade` again.
pub const HOP_BY_HOP: [&str; 8] = [
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authenticate",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// Whether `name` is a header of one hop, or one `Connection` names.
pub fn is_hop_by_hop(name: &str, connection: &[String]) -> bool {
    let name = name.to_ascii_lowercase();
    HOP_BY_HOP.contains(&name.as_str()) || connection.contains(&name)
}

/// The header names a `Connection` value lists, lower-cased.
pub fn connection_names(values: &[&str]) -> Vec<String> {
    values
        .iter()
        .flat_map(|value| value.split(','))
        .map(|name| name.trim().to_ascii_lowercase())
        .filter(|name| !name.is_empty())
        .collect()
}

/// A `Cookie` header without the mount's own cookie; `None` when nothing is
/// left to send.
pub fn without_mount_cookie(cookie: &str) -> Option<String> {
    let kept: Vec<&str> = cookie
        .split(';')
        .map(str::trim)
        .filter(|pair| !pair.is_empty())
        .filter(|pair| pair.split('=').next().map(str::trim) != Some(MOUNT_COOKIE))
        .collect();
    (!kept.is_empty()).then(|| kept.join("; "))
}

/// The `Content-Security-Policy` values of a response once only `pdo_origin`
/// may frame the app: every `frame-ancestors` directive of every policy is
/// replaced by `frame-ancestors <pdo_origin>`, the rest kept as written; a
/// response without a policy gets that one directive. `X-Frame-Options` is
/// the caller's to drop.
pub fn framed_only_by(policies: &[&str], pdo_origin: &str) -> Vec<String> {
    let ours = format!("frame-ancestors {pdo_origin}");
    if policies.iter().all(|value| value.trim().is_empty()) {
        return vec![ours];
    }
    policies
        .iter()
        .filter(|value| !value.trim().is_empty())
        .map(|value| {
            value
                .split(',')
                .map(|policy| {
                    let mut directives: Vec<&str> = policy
                        .split(';')
                        .map(str::trim)
                        .filter(|directive| !directive.is_empty())
                        .filter(|directive| {
                            let name = directive.split_whitespace().next().unwrap_or_default();
                            !name.eq_ignore_ascii_case("frame-ancestors")
                        })
                        .collect();
                    directives.push(&ours);
                    directives.join("; ")
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
        .collect()
}

/// `text` with the five HTML specials escaped.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn page(title: &str, sentence: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <title>{title}</title></head>\n<body><h1>{title}</h1>\n<p>{sentence}</p></body></html>\n"
    )
}

/// The 404 of a mount's origin: no mount de port has that name (never
/// mounted, unmounted, or its Run archived).
pub fn not_found_page(label: &str) -> String {
    page(
        "No app mounted here",
        &format!(
            "No port mount is named <code>{}</code>: it was unmounted, its Run archived, \
             or it never existed.",
            escaped(label)
        ),
    )
}

/// The 502 of a mount's origin: its app cannot be reached.
pub fn unreachable_page(port: u16, machine: &str, reason: &str) -> String {
    page(
        "The app does not answer",
        &format!(
            "Nothing listens on port {port} on {}: start the app, then reload. \
             <small>({})</small>",
            escaped(machine),
            escaped(reason)
        ),
    )
}

/// The 502 of an app that took the connection but gave no answer.
pub fn no_answer_page(port: u16, reason: &str) -> String {
    page(
        "The app does not answer",
        &format!(
            "The app on port {port} took the connection but sent no answer: check its log, \
             then reload. <small>({})</small>",
            escaped(reason)
        ),
    )
}

/// The 403 of an entry link used already, expired, or not this mount's:
/// `again` opens the app anew through PDO.
pub fn spent_ticket_page(again: &str) -> String {
    page(
        "This link was used already",
        &format!(
            "An entry link works once, within a minute. \
             <a href=\"{}\">Open the app again</a> through PDO.",
            escaped(again)
        ),
    )
}

/// The 403 of the cookie set by `/__pdo/enter` and not sent back: the browser
/// did not keep it, mostly in a frame whose PDO is another site than the
/// mount (a local daemon on `localhost`). `again` opens the app in its own tab.
pub fn cookie_lost_page(again: &str) -> String {
    page(
        "The browser did not keep this app's cookie",
        &format!(
            "Here, the browser refuses the cookie the app needs, as it does in a frame of \
             another site. <a href=\"{}\" target=\"_blank\" rel=\"noopener\">Open the app \
             in its own tab</a>.",
            escaped(again)
        ),
    )
}

/// The 403 of an entry link opened by a person who may not read the mount:
/// `sentence` is the refusal's, for a person.
pub fn refused_page(sentence: &str) -> String {
    page("You can't open this app", &escaped(sentence))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PDO: &str = "https://pdo.example.net";

    #[test]
    fn a_response_without_a_policy_may_be_framed_by_pdo_only() {
        assert_eq!(
            framed_only_by(&[], PDO),
            ["frame-ancestors https://pdo.example.net"]
        );
        assert_eq!(
            framed_only_by(&[" "], PDO),
            ["frame-ancestors https://pdo.example.net"]
        );
    }

    #[test]
    fn the_app_s_frame_ancestors_is_replaced_and_the_rest_kept() {
        assert_eq!(
            framed_only_by(
                &["default-src 'self'; Frame-Ancestors 'none'; img-src *"],
                PDO
            ),
            ["default-src 'self'; img-src *; frame-ancestors https://pdo.example.net"]
        );
        assert_eq!(
            framed_only_by(&["script-src 'self'", "frame-ancestors 'self'"], PDO),
            [
                "script-src 'self'; frame-ancestors https://pdo.example.net",
                "frame-ancestors https://pdo.example.net"
            ]
        );
        assert_eq!(
            framed_only_by(&["a 1, frame-ancestors x; b 2"], PDO),
            ["a 1; frame-ancestors https://pdo.example.net, b 2; frame-ancestors https://pdo.example.net"]
        );
    }

    #[test]
    fn the_connection_s_own_headers_never_cross() {
        let named = connection_names(&["keep-alive, X-Private", ""]);
        assert_eq!(named, ["keep-alive", "x-private"]);
        assert!(is_hop_by_hop("Transfer-Encoding", &[]));
        assert!(is_hop_by_hop("x-private", &named));
        assert!(!is_hop_by_hop("content-type", &named));
    }

    #[test]
    fn the_mount_s_cookie_stays_with_pdo() {
        assert_eq!(
            without_mount_cookie("a=1; __pdo_mount=secret; b=2").as_deref(),
            Some("a=1; b=2")
        );
        assert_eq!(without_mount_cookie("__pdo_mount=secret"), None);
    }

    #[test]
    fn the_error_pages_name_the_case_and_escape_what_they_quote() {
        let missing = not_found_page("<x>");
        assert!(
            missing.contains("&lt;x&gt;") && !missing.contains("<x>"),
            "{missing}"
        );
        let spent = spent_ticket_page("https://pdo.test/pages/a/open?to=/x&y");
        assert!(
            spent.contains("href=\"https://pdo.test/pages/a/open?to=/x&amp;y\""),
            "{spent}"
        );
        let lost = cookie_lost_page("https://pdo.test/pages/a/open?to=/x&y");
        assert!(
            lost.contains("href=\"https://pdo.test/pages/a/open?to=/x&amp;y\" target=\"_blank\""),
            "{lost}"
        );
        let refused = refused_page("No <read> here");
        assert!(refused.contains("<p>No &lt;read&gt; here</p>"), "{refused}");
        let down = unreachable_page(5150, "atelier", "connection refused");
        assert!(down.contains("port 5150 on atelier"), "{down}");
    }
}
