//! Whether the `pdo` PDO mounts in a Run's container starts there: where it is
//! mounted, and what to say when it does not.
//!
//! The daemon mounts its own executable, linked against the machine's glibc. In
//! an image whose glibc is older, or whose system or architecture is another
//! one, that file never starts: the agent works, then `pdo complete` and
//! `pdo fail` are both refused by the loader, and the node runs for ever. The
//! container itself is asked, once, before a node is handed to it.
//!
//! The exit code alone decides: a loader may warn on stderr that a **weak**
//! version is `not found` and start `pdo` all the same.

/// Where the container finds the `pdo` of the machine, mounted read-only.
pub const MOUNTED_PDO: &str = "/usr/local/bin/pdo";

/// Why a sandboxed Run cannot start: the mounted `pdo` does not start in its
/// container. `status` and `stderr` are what `docker exec` answered.
///
/// Both remedies end on a new Run: the image of a Run is frozen, and the mounts
/// of an existing container are never evaluated again.
pub fn pdo_cannot_start_reason(status: &str, stderr: &str) -> String {
    let missing_glibc = highest_missing_glibc(stderr);
    let detail = missing_glibc
        .or_else(|| last_line(stderr))
        .unwrap_or(status);
    let remedy = if missing_glibc.is_some() {
        "The image's glibc is older than the one `pdo` needs: install a published version of \
         `pdo` if this one was built from source, or choose in the staging profile an image as \
         recent as this machine, then launch a new Run"
    } else {
        "The image must be a Linux image of the same architecture as this `pdo`, with glibc: \
         choose another one in the staging profile, then launch a new Run"
    };
    format!(
        "the `pdo` of this machine cannot run in the sandbox image ({detail}), so its nodes \
         could never report back (`pdo complete`, `pdo fail`). {remedy}"
    )
}

/// The loader line naming the highest glibc version the image lacks: the one
/// the image must reach. A weak version is only a warning.
fn highest_missing_glibc(stderr: &str) -> Option<&str> {
    stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.contains("weak version"))
        .filter_map(|line| Some((missing_glibc_version(line)?, line)))
        .max_by(|(a, _), (b, _)| a.cmp(b))
        .map(|(_, line)| line)
}

/// The numbers of the version in ``version `GLIBC_2.34' not found``, so that
/// 2.42 ranks above 2.9. A version without numbers (`GLIBC_ABI_DT_RELR`) is
/// missing too, and ranks below every numbered one.
fn missing_glibc_version(line: &str) -> Option<Vec<u32>> {
    let (_, rest) = line.split_once("`GLIBC_")?;
    let (version, _) = rest.split_once("' not found")?;
    let numbers: Result<Vec<u32>, _> = version.split('.').map(str::parse).collect();
    Some(numbers.unwrap_or_default())
}

fn last_line(stderr: &str) -> Option<&str> {
    stderr.lines().map(str::trim).rfind(|line| !line.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `ubuntu:20.04` (glibc 2.31) answered to a `pdo` built on glibc 2.39.
    const UBUNTU_20_04: &str = "\
/usr/local/bin/pdo: /lib/x86_64-linux-gnu/libc.so.6: version `GLIBC_2.32' not found (required by /usr/local/bin/pdo)
/usr/local/bin/pdo: /lib/x86_64-linux-gnu/libc.so.6: version `GLIBC_2.33' not found (required by /usr/local/bin/pdo)
/usr/local/bin/pdo: /lib/x86_64-linux-gnu/libc.so.6: version `GLIBC_2.34' not found (required by /usr/local/bin/pdo)
/usr/local/bin/pdo: /lib/x86_64-linux-gnu/libc.so.6: weak version `GLIBC_2.39' not found (required by /usr/local/bin/pdo)
";

    fn missing(version: &str) -> String {
        format!("pdo: libc.so.6: version `GLIBC_{version}' not found (required by pdo)")
    }

    #[test]
    fn an_older_glibc_is_named_by_its_highest_missing_version_with_both_remedies() {
        let reason = pdo_cannot_start_reason("exit status: 1", UBUNTU_20_04);
        assert!(
            reason.contains(
                "(/usr/local/bin/pdo: /lib/x86_64-linux-gnu/libc.so.6: version `GLIBC_2.34' \
                 not found (required by /usr/local/bin/pdo))"
            ),
            "{reason}"
        );
        for other in ["GLIBC_2.32", "GLIBC_2.33", "GLIBC_2.39"] {
            assert!(!reason.contains(other), "one line only: {reason}");
        }
        assert!(
            reason.contains("`pdo complete`, `pdo fail`"),
            "the consequence: {reason}"
        );
        assert!(reason.contains("a published version of `pdo`"), "{reason}");
        assert!(
            reason.contains("an image as recent as this machine"),
            "{reason}"
        );
        assert!(reason.contains("launch a new Run"), "{reason}");
    }

    #[test]
    fn glibc_versions_compare_as_numbers() {
        for lines in [
            [missing("2.9"), missing("2.42")],
            [missing("2.42"), missing("2.9")],
        ] {
            let reason = pdo_cannot_start_reason("exit status: 1", &lines.join("\n"));
            assert!(reason.contains("GLIBC_2.42"), "{reason}");
            assert!(!reason.contains("GLIBC_2.9"), "{reason}");
        }
    }

    #[test]
    fn a_glibc_version_without_numbers_is_an_older_glibc_too() {
        let alone = pdo_cannot_start_reason("exit status: 1", &missing("ABI_DT_RELR"));
        assert!(alone.contains("GLIBC_ABI_DT_RELR"), "{alone}");
        assert!(alone.contains("a published version of `pdo`"), "{alone}");

        let both = [missing("2.38"), missing("ABI_DT_RELR")].join("\n");
        let reason = pdo_cannot_start_reason("exit status: 1", &both);
        assert!(reason.contains("GLIBC_2.38"), "{reason}");
    }

    #[test]
    fn another_system_asks_for_a_compatible_image_not_for_a_published_pdo() {
        for line in [
            "exec /usr/local/bin/pdo: exec format error",
            "exec /usr/local/bin/pdo: no such file or directory",
        ] {
            let reason = pdo_cannot_start_reason("exit status: 255", &format!("{line}\n\n"));
            assert!(reason.contains(&format!("({line})")), "{reason}");
            assert!(
                reason.contains("a Linux image of the same architecture as this `pdo`, with glibc"),
                "{reason}"
            );
            assert!(reason.contains("launch a new Run"), "{reason}");
            assert!(!reason.contains("published version"), "{reason}");
        }
    }

    #[test]
    fn a_silent_failure_is_named_by_its_exit_status() {
        let reason = pdo_cannot_start_reason("exit status: 139", " \n");
        assert!(reason.contains("(exit status: 139)"), "{reason}");
    }
}
