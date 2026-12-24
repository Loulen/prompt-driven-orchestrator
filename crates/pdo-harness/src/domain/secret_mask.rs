//! The **masking** of a Transcript gardé (ADR draft « l'archivage garde le
//! Transcript »): the secrets a transcript shows in clear, replaced by a fixed
//! marker before the durable copy is written. Pure: text in, text out.
//!
//! Recognised: the known prefixes (Anthropic, GitHub, GitLab, PDO and Runner
//! tokens, AWS access keys), private keys, JWTs, the value of an
//! authorization header, the value of an assignment whose name says it holds
//! a secret (`*TOKEN*=`, `*SECRET*=`, `*PASSWORD*=`, `*API_KEY*=`), the values
//! of the Run's declared secret variables, and the secrets given to the Run,
//! known by their fingerprint only. A false positive masks a harmless text;
//! e-mail addresses are left alone.
//!
//! A JSONL line stays valid JSON: a line that parses is masked string by
//! string (the value of a key that names a secret masked whole), its usage
//! fields (tokens, model, ids) never touched, and written back compact, its
//! keys in serde_json's order, only when something was masked; any other
//! line is masked as text, never across a quote or a backslash.

use std::borrow::Cow;

use super::secret_fingerprint::KnownSecrets;

/// What a masked secret reads as.
pub const MARKER: &str = "[masked by PDO]";

/// The keys whose value is never masked: the usage a cost reads, the model,
/// the ids and the shape of an entry.
const UNTOUCHED_KEYS: [&str; 15] = [
    "usage",
    "model",
    "id",
    "uuid",
    "parentUuid",
    "sessionId",
    "session_id",
    "requestId",
    "message_id",
    "tool_use_id",
    "timestamp",
    "type",
    "role",
    "cwd",
    "version",
];

/// Prefixes followed by the token's body: `(prefix, shortest body)`.
const PREFIXES: [(&str, usize); 10] = [
    ("sk-ant-", 16),
    ("github_pat_", 16),
    ("ghp_", 16),
    ("gho_", 16),
    ("ghu_", 16),
    ("ghs_", 16),
    ("ghr_", 16),
    ("glpat-", 16),
    ("AKIA", 16),
    ("ASIA", 16),
];

/// Names that say an assignment holds a secret (compared upper-cased).
const SECRET_NAMES: [&str; 6] = ["TOKEN", "SECRET", "PASSWORD", "PASSWD", "API_KEY", "APIKEY"];

/// The shortest secret value masked, declared or given: shorter ones would mask
/// ordinary words.
pub const SHORTEST_DECLARED: usize = 4;

/// Mask one line of a transcript file. `secrets`: those the Run declares or
/// was given.
pub fn mask_line<'a>(line: &'a str, secrets: &KnownSecrets) -> Cow<'a, str> {
    let trimmed = line.trim_end_matches(['\n', '\r']);
    if let Ok(mut value) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if !mask_value(&mut value, secrets) {
            return Cow::Borrowed(line);
        }
        let mut out = serde_json::to_string(&value).unwrap_or_else(|_| trimmed.to_string());
        out.push_str(&line[trimmed.len()..]);
        return Cow::Owned(out);
    }
    mask_text(line, secrets)
}

/// Mask the strings of `value`, its untouched keys aside; whether any changed.
fn mask_value(value: &mut serde_json::Value, secrets: &KnownSecrets) -> bool {
    match value {
        serde_json::Value::String(text) => match mask_text(text, secrets) {
            Cow::Owned(masked) => {
                *text = masked;
                true
            }
            Cow::Borrowed(_) => false,
        },
        serde_json::Value::Array(items) => items
            .iter_mut()
            .fold(false, |changed, item| mask_value(item, secrets) | changed),
        serde_json::Value::Object(map) => map
            .iter_mut()
            .filter(|(key, _)| !UNTOUCHED_KEYS.contains(&key.as_str()))
            .fold(false, |changed, (key, item)| {
                (mask_keyed(key, item) || mask_value(item, secrets)) | changed
            }),
        _ => false,
    }
}

/// The string value of a key that says it holds a secret (`"password":
/// "…"`, `"Authorization": "Bearer …"`), masked whole, its scheme kept.
fn mask_keyed(key: &str, item: &mut serde_json::Value) -> bool {
    let serde_json::Value::String(text) = item else {
        return false;
    };
    let upper = key.to_ascii_uppercase();
    let header = matches!(upper.as_str(), "AUTHORIZATION" | "X-API-KEY");
    if !header && !SECRET_NAMES.iter().any(|name| upper.contains(name)) {
        return false;
    }
    let bytes = text.as_bytes();
    let mut from = 0;
    let scheme_end = run_end(bytes, 0, |c| c.is_ascii_alphabetic());
    let scheme = text[..scheme_end].to_ascii_lowercase();
    if header && matches!(scheme.as_str(), "bearer" | "basic" | "token") {
        from = run_end(bytes, scheme_end, |c| c == b' ');
    }
    let Some((start, end)) = value_span(bytes, from) else {
        return false;
    };
    *text = replace(text, vec![(start, end)]);
    true
}

/// Mask the secrets of a free text.
pub fn mask_text<'a>(text: &'a str, secrets: &KnownSecrets) -> Cow<'a, str> {
    let mut spans = Vec::new();
    known_spans(text, secrets, &mut spans);
    private_key_spans(text, &mut spans);
    prefix_spans(text, &mut spans);
    jwt_spans(text, &mut spans);
    header_spans(text, &mut spans);
    assignment_spans(text, &mut spans);
    if spans.is_empty() {
        return Cow::Borrowed(text);
    }
    Cow::Owned(replace(text, spans))
}

/// `text` with every span (byte ranges, possibly overlapping) replaced by the marker.
fn replace(text: &str, mut spans: Vec<(usize, usize)>) -> String {
    spans.sort_unstable();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for (start, end) in spans {
        if end <= at {
            continue;
        }
        if start >= at {
            out.push_str(&text[at..start]);
            out.push_str(MARKER);
        }
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// A character a token is made of.
fn token_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
}

/// Where the run of bytes `accept` takes from `from` ends.
fn run_end(bytes: &[u8], from: usize, accept: impl Fn(u8) -> bool) -> usize {
    bytes[from..]
        .iter()
        .position(|&c| !accept(c))
        .map_or(bytes.len(), |n| from + n)
}

/// `end` moved back before the dots that close `from..end`: a dot ending a
/// token is the full stop of its sentence, not part of the secret.
fn without_final_dots(bytes: &[u8], from: usize, mut end: usize) -> usize {
    while end > from && bytes[end - 1] == b'.' {
        end -= 1;
    }
    end
}

/// Whether `at` starts a word: the byte before is no token character.
fn word_start(bytes: &[u8], at: usize) -> bool {
    at == 0 || !token_char(bytes[at - 1])
}

fn known_spans(text: &str, secrets: &KnownSecrets, spans: &mut Vec<(usize, usize)>) {
    for secret in &secrets.fingerprints {
        secret.spans(text, spans);
    }
    let values = secrets.values.iter();
    for secret in values.filter(|s| s.len() >= SHORTEST_DECLARED) {
        spans.extend(
            text.match_indices(secret.as_str())
                .map(|(at, found)| (at, at + found.len())),
        );
    }
}

fn prefix_spans(text: &str, spans: &mut Vec<(usize, usize)>) {
    let bytes = text.as_bytes();
    for (prefix, shortest) in PREFIXES {
        for (at, _) in text.match_indices(prefix) {
            if !word_start(bytes, at) {
                continue;
            }
            let body = at + prefix.len();
            let aws = prefix.starts_with('A');
            // Its length counts the final dots (a token cut short by an
            // ellipsis is still one); its span leaves them to the text.
            let (end, long_enough) = if aws {
                let end = run_end(bytes, body, |c| {
                    c.is_ascii_uppercase() || c.is_ascii_digit()
                });
                let exact = end - body == shortest;
                (
                    end,
                    exact && (end == bytes.len() || !token_char(bytes[end])),
                )
            } else {
                let run = run_end(bytes, body, |c| token_char(c) || c == b'.');
                (without_final_dots(bytes, body, run), run - body >= shortest)
            };
            if long_enough && end > body {
                spans.push((at, end));
            }
        }
    }
    pdo_token_spans(text, spans);
}

/// `pdo_<kind>_<body>`: the tokens PDO and its Runners hand out.
fn pdo_token_spans(text: &str, spans: &mut Vec<(usize, usize)>) {
    let bytes = text.as_bytes();
    for (at, _) in text.match_indices("pdo_") {
        if !word_start(bytes, at) {
            continue;
        }
        let kind_end = run_end(bytes, at + 4, |c| c.is_ascii_lowercase());
        if kind_end == at + 4 || bytes.get(kind_end) != Some(&b'_') {
            continue;
        }
        let end = run_end(bytes, kind_end + 1, |c| c.is_ascii_alphanumeric());
        if end - (kind_end + 1) >= 20 {
            spans.push((at, end));
        }
    }
}

fn private_key_spans(text: &str, spans: &mut Vec<(usize, usize)>) {
    const BEGIN: &str = "-----BEGIN ";
    for (at, _) in text.match_indices(BEGIN) {
        let head_end = text[at..].find("-----\n").map(|n| at + n);
        let header_end = head_end.unwrap_or(text.len()).min(at + 80);
        // Bytes, not `str`: `at + 80` may fall inside a character.
        let header = &text.as_bytes()[at..header_end];
        if !header.windows(11).any(|w| w == b"PRIVATE KEY") {
            continue;
        }
        let end = match text[at + BEGIN.len()..].find("-----END ") {
            Some(n) => {
                let close = at + BEGIN.len() + n + "-----END ".len();
                text[close..]
                    .find("-----")
                    .map_or(text.len(), |m| close + m + 5)
            }
            None => text.trim_end_matches(['\n', '\r']).len(),
        };
        // In a raw JSON line, never across the string's closing quote.
        let end = text[at..end].find('"').map_or(end, |q| at + q);
        spans.push((at, end));
    }
}

fn jwt_spans(text: &str, spans: &mut Vec<(usize, usize)>) {
    let bytes = text.as_bytes();
    for (at, _) in text.match_indices("eyJ") {
        if !word_start(bytes, at) {
            continue;
        }
        let mut end = at;
        let mut parts = 0;
        loop {
            let part_end = run_end(bytes, end, token_char);
            if part_end - end < 8 {
                break;
            }
            parts += 1;
            end = part_end;
            if parts == 3 || bytes.get(end) != Some(&b'.') {
                break;
            }
            end += 1;
        }
        if parts == 3 {
            spans.push((at, end));
        }
    }
}

/// The value of an `Authorization` (or `X-Api-Key`) header: `Authorization:
/// Bearer <value>`, `authorization=token <value>`.
fn header_spans(text: &str, spans: &mut Vec<(usize, usize)>) {
    let lower = text.to_ascii_lowercase();
    let bytes = text.as_bytes();
    for name in ["authorization", "x-api-key"] {
        for (at, _) in lower.match_indices(name) {
            let mut i = at + name.len();
            i = run_end(bytes, i, |c| c == b'"' || c == b'\'');
            if !matches!(bytes.get(i), Some(b':' | b'=')) {
                continue;
            }
            i = run_end(bytes, i + 1, |c| c == b' ' || c == b'"' || c == b'\'');
            let scheme_end = run_end(bytes, i, |c| c.is_ascii_alphabetic());
            let scheme = &lower[i..scheme_end];
            if matches!(scheme, "bearer" | "basic" | "token")
                && bytes.get(scheme_end) == Some(&b' ')
            {
                i = run_end(bytes, scheme_end, |c| c == b' ');
            }
            if let Some(span) = value_span(bytes, i) {
                spans.push(span);
            }
        }
    }
}

/// `NAME=value` or `NAME: value` whose name says it holds a secret.
fn assignment_spans(text: &str, spans: &mut Vec<(usize, usize)>) {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_') || !word_start(bytes, i) {
            i += 1;
            continue;
        }
        let name_end = run_end(bytes, i, |c| c.is_ascii_alphanumeric() || c == b'_');
        let written = &text[i..name_end];
        let name = written.to_ascii_uppercase();
        i = name_end;
        if !SECRET_NAMES.iter().any(|secret| name.contains(secret)) {
            continue;
        }
        let mut at = run_end(bytes, name_end, |c| c == b'"' || c == b'\'');
        // `name: value` only for an identifier (`api_key:`, `GITHUB_TOKEN:`),
        // never a word of prose (`the token: …`).
        let identifier = written.contains('_') || written == name;
        match bytes.get(at) {
            Some(b'=') => {}
            Some(b':') if identifier => {}
            _ => continue,
        }
        at = run_end(bytes, at + 1, |c| c == b' ' || c == b'"' || c == b'\'');
        if let Some(span) = value_span(bytes, at) {
            spans.push(span);
        }
    }
}

/// The secret value starting at `from`: up to a space, a quote, a backslash
/// or a separator; none for a reference (`$VAR`, `${…}`, `<…>`), a number or
/// a value too short to be one.
fn value_span(bytes: &[u8], from: usize) -> Option<(usize, usize)> {
    let end = run_end(bytes, from, |c| {
        !c.is_ascii_whitespace() && !matches!(c, b'"' | b'\'' | b'\\' | b',' | b';' | b'&' | b'`')
    });
    let long_enough = end - from >= 6;
    let end = without_final_dots(bytes, from, end);
    let value = &bytes[from..end];
    let reference = matches!(value.first(), Some(b'$' | b'<' | b'{' | b'*' | b'['));
    let number = value.iter().all(|c| c.is_ascii_digit() || *c == b'.');
    (long_enough && !value.is_empty() && !reference && !number).then_some((from, end))
}

#[cfg(test)]
#[path = "secret_mask_tests.rs"]
mod tests;
