//! How the Dépôts de référence are named and said: their directory name, a
//! URL without its credentials, the setting in the Runner's log.

use pdo_extension_api::ReferenceRepos;

/// The setting, as the Runner's log says it at its start.
pub(crate) fn describe(setting: ReferenceRepos) -> String {
    if !setting.enabled {
        return "no reference repository (--reference off)".to_string();
    }
    let age = setting.max_age.as_secs();
    let age = [(86_400, "d"), (3600, "h"), (60, "m")]
        .iter()
        .find(|(unit, _)| age >= *unit && age.is_multiple_of(*unit))
        .map_or(format!("{age}s"), |(unit, name)| {
            format!("{}{name}", age / unit)
        });
    format!(
        "reference repositories within {} MiB, removed after {age} unused",
        setting.max_bytes >> 20
    )
}

/// `url` without the credentials it may carry (`scheme://user:secret@host`).
pub(crate) fn redact(url: &str) -> String {
    if let Some((scheme, rest)) = url.split_once("://") {
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        if let Some((_, host)) = authority.rsplit_once('@') {
            return format!("{scheme}://{host}/{path}")
                .trim_end_matches('/')
                .to_string();
        }
    }
    url.to_string()
}

/// The name of the Dépôt de référence of `url`: readable, its credentials
/// left out, the same for the forms of one `origin` (a trailing `/` or
/// `.git`), with a hash that keeps two `origin`s apart.
pub(crate) fn key_of(url: &str) -> String {
    let normal = redact(url);
    let normal = normal.trim_end_matches('/');
    let normal = normal.strip_suffix(".git").unwrap_or(normal);
    let readable: String = normal
        .split_once("://")
        .map_or(normal, |(_, rest)| rest)
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    // ASCII only: its last 48 characters are its last 48 bytes.
    let readable = readable.trim_matches(['-', '.']);
    let readable = &readable[readable.len().saturating_sub(48)..];
    format!(
        "{}-{:016x}",
        readable.trim_start_matches(['-', '.']),
        fnv1a(normal)
    )
}

/// A stable 64-bit hash (FNV-1a): the same name from one build to the next.
fn fnv1a(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}
