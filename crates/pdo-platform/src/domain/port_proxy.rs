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

/// The look of the daemon's own pages at a mount's origin: a card in PDO's
/// dark colours, readable in PDO's frame and alone, no script, no file.
const PAGE_STYLE: &str = "\
:root{color-scheme:dark}\
body{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;\
background:#17181b;color:#c9cbd1;font:14px/1.55 system-ui,-apple-system,'Segoe UI',sans-serif}\
main{max-width:30rem;margin:1.5rem;padding:1.25rem 1.5rem;border:1px solid #2c2e33;\
border-radius:6px;background:#1e1f23}\
h1{margin:0 0 .5rem;font-size:15px;font-weight:600;color:#ececef}\
p{margin:.4rem 0}\
code{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:.92em;color:#f2a7b4}\
small{display:block;margin-top:.8rem;color:#8b8e96}\
a{color:#7fa6ff}";

/// A page of the daemon: `title` (text) in the tab, `heading` and `sentence`
/// (HTML, already escaped) in its card.
fn page(title: &str, heading: &str, sentence: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width\">\
         <title>{title}</title><style>{PAGE_STYLE}</style></head>\n\
         <body><main><h1>{heading}</h1>\n<p>{sentence}</p></main></body></html>\n"
    )
}

/// A page whose heading is its title.
fn titled(title: &str, sentence: &str) -> String {
    page(title, title, sentence)
}

/// The 404 of a mount's origin: no mount de port has that name (never
/// mounted, unmounted, or its Run archived).
pub fn not_found_page(label: &str) -> String {
    titled(
        "No app mounted here",
        &format!(
            "No port mount is named <code>{}</code>: it was unmounted, its Run archived, \
             or it never existed.",
            escaped(label)
        ),
    )
}

/// The heading of a 502: the mount whose app does not answer.
fn no_answer_heading(name: &str) -> String {
    format!(
        "502 · The app of mount <code>{}</code> does not answer",
        escaped(name)
    )
}

/// The machine the app of a mount de port runs on, as its 502 names it: the
/// daemon's own, by its host name when it is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppMachine(pub Option<String>);

impl AppMachine {
    /// The machine in a page's sentence: its name in code, what it is in words.
    fn html(&self) -> String {
        match &self.0 {
            Some(host) => format!("<code>{}</code>, the daemon's machine", escaped(host)),
            None => "the daemon's machine".to_string(),
        }
    }
}

impl std::fmt::Display for AppMachine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            Some(host) => write!(f, "{host}, the daemon's machine"),
            None => f.write_str("the daemon's machine"),
        }
    }
}

/// The 502 of a mount's origin: its app cannot be reached.
pub fn unreachable_page(name: &str, port: u16, machine: &AppMachine, reason: &str) -> String {
    page(
        "The app does not answer",
        &no_answer_heading(name),
        &format!(
            "Nothing listens on port <code>{port}</code> of {}. The app may have \
             stopped, or not started yet: start it, then reload. <small>{}</small>",
            machine.html(),
            escaped(reason)
        ),
    )
}

/// The 502 of an app that took the connection but gave no answer.
pub fn no_answer_page(name: &str, port: u16, reason: &str) -> String {
    page(
        "The app does not answer",
        &no_answer_heading(name),
        &format!(
            "The app on port <code>{port}</code> took the connection but sent no answer: \
             check its log, then reload. <small>{}</small>",
            escaped(reason)
        ),
    )
}

/// The 403 of an entry link used already, expired, or not this mount's:
/// `again` opens the app anew, through the entry of its mount.
pub fn spent_ticket_page(again: &str) -> String {
    titled(
        "This link was used already",
        &format!(
            "An entry link works once, within a minute. \
             <a href=\"{}\">Open the app again</a>.",
            escaped(again)
        ),
    )
}

/// The 403 of the cookie set by `/__pdo/enter` and not sent back: the browser
/// did not keep it, mostly in a frame whose PDO is another site than the
/// mount (a local daemon on `localhost`). `again` opens the app in its own tab.
pub fn cookie_lost_page(again: &str) -> String {
    titled(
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
    titled("You can't open this app", &escaped(sentence))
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
        let down = unreachable_page(
            "pbc-50",
            5150,
            &AppMachine(Some("aws-2".into())),
            "connection refused",
        );
        assert!(
            down.contains("502 · The app of mount <code>pbc-50</code> does not answer"),
            "{down}"
        );
        assert!(
            down.contains("port <code>5150</code> of <code>aws-2</code>"),
            "{down}"
        );
        assert!(down.contains("<style>"), "a styled card, alone or framed");
    }

    #[test]
    fn the_daemons_machine_is_named_beside_its_host_name_never_inside_it() {
        let named = unreachable_page("a", 5150, &AppMachine(Some("pc-42".into())), "refused");
        assert!(
            named.contains("port <code>5150</code> of <code>pc-42</code>, the daemon's machine."),
            "{named}"
        );
        let unknown = unreachable_page("a", 5150, &AppMachine(None), "refused");
        assert!(
            unknown.contains("port <code>5150</code> of the daemon's machine."),
            "{unknown}"
        );
        assert_eq!(
            AppMachine(Some("pc-42".into())).to_string(),
            "pc-42, the daemon's machine"
        );
        assert_eq!(AppMachine(None).to_string(), "the daemon's machine");
    }

    #[test]
    fn the_pages_of_a_mounts_origin_name_no_product() {
        let pages = [
            spent_ticket_page("/x"),
            cookie_lost_page("/x"),
            unreachable_page("a", 1, &AppMachine(None), "r"),
            no_answer_page("a", 1, "r"),
            not_found_page("a"),
            refused_page("r"),
        ];
        for page in pages {
            assert!(!page.contains("PDO"), "{page}");
        }
    }
}
