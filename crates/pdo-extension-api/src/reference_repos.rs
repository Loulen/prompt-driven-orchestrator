//! The Dépôts de référence of a provided Runner (API 0.48): what `pdo runner`
//! keeps of each repository it clones, so that the next Run of that
//! repository fetches what changed instead of cloning it whole.
//!
//! The setting is the Runner's, read from its command line
//! ([`RunnerModeArgs::reference_repos`]): the core's `pdo runner` mode reads it
//! there, and so can the extension that carries its link, to show it in the
//! Runner's card. Both read it through this one function, defaults included.

use std::time::Duration;

use crate::RunnerModeArgs;

/// How a Runner keeps its Dépôts de référence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ReferenceRepos {
    /// Whether the Runner keeps any (`--reference on|off`, on by default).
    /// Off (« sans partage »), every Run is cloned from its `origin` as
    /// before, and no Dépôt de référence stays on the Runner.
    pub enabled: bool,
    /// The bound on their total size (`--reference-max-size`, `10G` by
    /// default): past it, the least recently used are removed.
    pub max_bytes: u64,
    /// How long one stays unused before the Runner removes it
    /// (`--reference-max-age`, `7d` by default).
    pub max_age: Duration,
}

impl ReferenceRepos {
    /// The defaults: on, 10 GiB, 7 days.
    pub const DEFAULT: Self = Self {
        enabled: true,
        max_bytes: 10 * 1024 * 1024 * 1024,
        max_age: Duration::from_secs(7 * 24 * 3600),
    };

    /// Off: no Dépôt de référence (« sans partage »).
    pub fn off() -> Self {
        Self {
            enabled: false,
            ..Self::DEFAULT
        }
    }

    /// On, with these bounds.
    pub fn bounded(max_bytes: u64, max_age: Duration) -> Self {
        Self {
            enabled: true,
            max_bytes,
            max_age,
        }
    }
}

impl Default for ReferenceRepos {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl RunnerModeArgs {
    /// The Runner's Dépôts de référence, from `--reference on|off`,
    /// `--reference-max-size <size>` (bytes, or with a suffix `K`, `M`, `G`,
    /// `T`, powers of 1024) and `--reference-max-age <duration>` (seconds, or
    /// with a suffix `s`, `m`, `h`, `d`). `Err` names the argument it cannot
    /// read.
    pub fn reference_repos(&self) -> Result<ReferenceRepos, String> {
        let mut setting = ReferenceRepos::DEFAULT;
        if let Some(v) = self.value("reference") {
            setting.enabled = match v {
                "on" | "true" | "yes" => true,
                "off" | "false" | "no" => false,
                other => return Err(format!("--reference must be `on` or `off`, not `{other}`")),
            };
        }
        if let Some(v) = self.value("reference-max-size") {
            setting.max_bytes = parse_size(v).ok_or_else(|| {
                format!("--reference-max-size must be a size such as `10G` or `500M`, not `{v}`")
            })?;
        }
        if let Some(v) = self.value("reference-max-age") {
            setting.max_age = parse_duration(v).ok_or_else(|| {
                format!("--reference-max-age must be a duration such as `7d` or `12h`, not `{v}`")
            })?;
        }
        Ok(setting)
    }
}

/// `10G`, `500M`, `64K`, `1T` (powers of 1024) or plain bytes.
fn parse_size(text: &str) -> Option<u64> {
    let text = text.trim();
    let (number, unit) = split_unit(text);
    let factor: u64 = match unit.to_ascii_uppercase().as_str() {
        "" | "B" => 1,
        "K" | "KB" | "KIB" => 1 << 10,
        "M" | "MB" | "MIB" => 1 << 20,
        "G" | "GB" | "GIB" => 1 << 30,
        "T" | "TB" | "TIB" => 1 << 40,
        _ => return None,
    };
    number.parse::<u64>().ok()?.checked_mul(factor)
}

/// `7d`, `12h`, `30m`, `45s` or plain seconds.
fn parse_duration(text: &str) -> Option<Duration> {
    let text = text.trim();
    let (number, unit) = split_unit(text);
    let factor: u64 = match unit {
        "" | "s" => 1,
        "m" => 60,
        "h" => 3600,
        "d" => 24 * 3600,
        _ => return None,
    };
    Some(Duration::from_secs(
        number.parse::<u64>().ok()?.checked_mul(factor)?,
    ))
}

/// The leading digits and what follows them.
fn split_unit(text: &str) -> (&str, &str) {
    let digits = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    (&text[..digits], text[digits..].trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> RunnerModeArgs {
        RunnerModeArgs::new(list.iter().map(|s| s.to_string()).collect())
    }

    #[test]
    fn without_an_argument_the_runner_keeps_them_within_the_defaults() {
        assert_eq!(
            args(&["--root", "/r"]).reference_repos(),
            Ok(ReferenceRepos::DEFAULT)
        );
        const { assert!(ReferenceRepos::DEFAULT.enabled) };
    }

    #[test]
    fn the_setting_reads_its_switch_its_size_and_its_age() {
        let setting = args(&[
            "--reference",
            "on",
            "--reference-max-size=500M",
            "--reference-max-age",
            "12h",
        ])
        .reference_repos()
        .unwrap();
        assert_eq!(
            setting,
            ReferenceRepos::bounded(500 << 20, Duration::from_secs(12 * 3600))
        );
        assert!(
            !args(&["--reference=off"])
                .reference_repos()
                .unwrap()
                .enabled
        );
    }

    #[test]
    fn sizes_and_durations_read_their_units() {
        assert_eq!(parse_size("2048"), Some(2048));
        assert_eq!(parse_size("10G"), Some(10 << 30));
        assert_eq!(parse_size("64k"), Some(64 << 10));
        assert_eq!(parse_size("ten"), None);
        assert_eq!(parse_duration("90"), Some(Duration::from_secs(90)));
        assert_eq!(parse_duration("7d"), Some(Duration::from_secs(7 * 86_400)));
        assert_eq!(parse_duration("3w"), None);
    }

    #[test]
    fn an_unreadable_value_is_refused_naming_its_argument() {
        let err = args(&["--reference", "maybe"])
            .reference_repos()
            .unwrap_err();
        assert!(err.contains("--reference "), "{err}");
        let err = args(&["--reference-max-size", "lots"])
            .reference_repos()
            .unwrap_err();
        assert!(err.contains("--reference-max-size"), "{err}");
        let err = args(&["--reference-max-age", "soon"])
            .reference_repos()
            .unwrap_err();
        assert!(err.contains("--reference-max-age"), "{err}");
    }
}
