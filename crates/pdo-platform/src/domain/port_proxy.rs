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

/// `text` escaped, each span between backticks set as code: a name quoted
/// as the logs quote it (`` Runner `aws-2` ``) reads as a name, never as a
/// stray backtick. An odd count of backticks cannot be paired for sure: the
/// text is then only escaped, its backticks as written.
fn quoted(text: &str) -> String {
    if text.matches('`').count() % 2 == 1 {
        return escaped(text);
    }
    let mut out = String::new();
    for (i, part) in text.split('`').enumerate() {
        match i {
            0 => {}
            _ if i % 2 == 1 => out.push_str("<code>"),
            _ => out.push_str("</code>"),
        }
        out.push_str(&escaped(part));
    }
    out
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

/// Why the app of a mount de port cannot be reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialCause {
    /// Nothing listens on its port, on the machine it runs on.
    NothingListens,
    /// The Runner of its Run is not linked to PDO now.
    RunnerDisconnected,
    /// The Runner of its Run runs a `pdo` without port streams.
    RunnerTooOld,
    /// Too many connections to the mount at once.
    Busy,
}

/// The 502 of a mount's origin: the app of mount `name`, on port `port` of
/// `machine` (a name between backticks reads as code), cannot be reached, for
/// `cause`; `reason` is the detail, quoted small.
pub fn unreachable_page(
    name: &str,
    cause: DialCause,
    port: u16,
    machine: &str,
    reason: &str,
) -> String {
    let (title, sentence) = match cause {
        DialCause::NothingListens => (
            "The app does not answer",
            format!(
                "Nothing listens on port <code>{port}</code> of {}. The app may have \
                 stopped, or not started yet: start it, then reload.",
                quoted(machine)
            ),
        ),
        DialCause::RunnerDisconnected => (
            "The app's Runner is disconnected",
            format!(
                "The app on port {port} runs on {}, which is not linked now: \
                 reload once it is back, the link stays the same.",
                quoted(machine)
            ),
        ),
        DialCause::RunnerTooOld => (
            "The app's Runner is too old",
            format!(
                "The app on port {port} runs on {}, whose pdo cannot carry it: \
                 update pdo there, then reload.",
                quoted(machine)
            ),
        ),
        DialCause::Busy => (
            "Too many connections",
            format!(
                "The app on port {port} has as many connections open as one mount \
                 carries: close a tab of it, then reload."
            ),
        ),
    };
    let heading = match cause {
        DialCause::NothingListens => no_answer_heading(name),
        _ => format!("502 · {title}"),
    };
    page(
        title,
        &heading,
        &format!("{sentence} <small>{}</small>", quoted(reason)),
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
            quoted(reason)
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
            DialCause::NothingListens,
            5150,
            "`aws-2`, the daemon's machine",
            "connection refused",
        );
        assert!(
            down.contains("502 · The app of mount <code>pbc-50</code> does not answer"),
            "{down}"
        );
        assert!(
            down.contains(
                "port <code>5150</code> of <code>aws-2</code>, the daemon&#39;s machine."
            ),
            "{down}"
        );
        assert!(down.contains("<style>"), "a styled card, alone or framed");
        let cut = unreachable_page(
            "pbc-50",
            DialCause::RunnerDisconnected,
            5150,
            "Runner `aws-2`",
            "no heartbeat",
        );
        assert!(cut.contains("Runner is disconnected"), "{cut}");
        assert!(cut.contains("Runner <code>aws-2</code>"), "{cut}");
        assert!(!cut.contains('`'), "{cut}");
        let old = unreachable_page(
            "a",
            DialCause::RunnerTooOld,
            5150,
            "Runner `aws-2`",
            "rev 6",
        );
        assert!(old.contains("update pdo there"), "{old}");
        let busy = unreachable_page("a", DialCause::Busy, 5150, "x", "32 open");
        assert!(busy.contains("Too many connections"), "{busy}");
    }

    #[test]
    fn a_name_between_backticks_reads_as_code_and_stays_escaped() {
        assert_eq!(quoted("Runner `a<b`"), "Runner <code>a&lt;b</code>");
        assert_eq!(quoted("`x` and `y`"), "<code>x</code> and <code>y</code>");
        assert_eq!(quoted("a `b c `d` e"), "a `b c `d` e");
        assert_eq!(quoted("plain"), "plain");
    }

    #[test]
    fn the_pages_of_a_mounts_origin_name_no_product() {
        let causes = [
            DialCause::NothingListens,
            DialCause::RunnerDisconnected,
            DialCause::RunnerTooOld,
            DialCause::Busy,
        ];
        let mut pages: Vec<String> = causes
            .into_iter()
            .map(|cause| unreachable_page("a", cause, 1, "m", "r"))
            .collect();
        pages.extend([
            spent_ticket_page("/x"),
            cookie_lost_page("/x"),
            no_answer_page("a", 1, "r"),
            not_found_page("a"),
            refused_page("r"),
        ]);
        for page in pages {
            assert!(!page.contains("PDO"), "{page}");
        }
    }
}
