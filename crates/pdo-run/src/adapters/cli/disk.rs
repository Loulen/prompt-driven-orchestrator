//! `pdo disk`: the Santé du disque (`GET /disk/health`) in a terminal, or as
//! its JSON (`--json`) for a janitor pipeline (`pdo disk --json | jq .level`).
//! Exits 0 whatever the level: it reports, it decides nothing.

use anyhow::{Context, Result};

use super::cli_daemon_url;
use super::reap::{human_bytes, reap_status_label};
use crate::application::disk_health::{DiskFilesystem, DiskHealth, RunFootprint, RunnerDiskHealth};
use crate::domain::disk_health::DiskLevel;

pub fn run_disk(json: bool) -> Result<()> {
    let url = cli_daemon_url();
    let client = reqwest::blocking::Client::builder()
        .default_headers(pdo_kernel::env::cli_headers())
        .build()
        .unwrap_or_default();
    let body = client
        .get(format!("{url}/disk/health"))
        .send()
        .context("failed to reach daemon (GET /disk/health)")?
        .error_for_status()
        .context("daemon rejected GET /disk/health")?
        .text()
        .context("failed to read /disk/health response")?;
    if json {
        // The route's answer as is: a field this CLI does not know survives.
        println!("{}", body.trim_end());
        return Ok(());
    }
    let health: DiskHealth =
        serde_json::from_str(&body).context("failed to parse /disk/health response")?;
    print!("{}", render_disk(&health));
    Ok(())
}

fn level_label(level: DiskLevel) -> &'static str {
    match level {
        DiskLevel::Ok => "OK",
        DiskLevel::Warn => "WARN",
        DiskLevel::Critical => "CRITICAL",
    }
}

/// The text of `pdo disk`: one line per filesystem, then the Runs, largest
/// first; with provided Runners, one such block per Runner, the embedded one
/// (the daemon's disk) first. The reduced form (a non-administrator) prints
/// the level alone.
pub(crate) fn render_disk(health: &DiskHealth) -> String {
    let t = health.thresholds;
    let thresholds = format!("(warn {} %, critical {} %)", t.warn_pct, t.critical_pct);
    let mut out = String::new();
    let Some(filesystems) = &health.filesystems else {
        out.push_str(&format!(
            "Disk {}  {thresholds}\nThe figures are for the administrators of this PDO.\n",
            level_label(health.level)
        ));
        return out;
    };
    let provided: Vec<&RunnerDiskHealth> = health
        .runners
        .iter()
        .flatten()
        .filter(|r| !r.embedded)
        .collect();
    if !provided.is_empty() {
        out.push_str(&format!(
            "Disk {}, worst of {} Runner(s)\n\nRunner embedded (this daemon)\n",
            level_label(health.level),
            provided.len() + 1
        ));
    }
    if filesystems.is_empty() {
        out.push_str(&format!(
            "No filesystem of the runs could be read  {thresholds}\n"
        ));
    }
    render_block(
        &mut out,
        filesystems,
        health.runs.as_deref().unwrap_or_default(),
        health.measured_at.as_deref(),
        &thresholds,
        "Runs: not measured yet (the daemon measures them every 5 minutes)",
    );
    for runner in provided {
        let lost = if runner.lost { " · lost" } else { "" };
        match runner.age_secs {
            Some(age) => out.push_str(&format!(
                "\nRunner `{}`{lost} · reported {}\n",
                runner.runner,
                ago(age)
            )),
            None => {
                out.push_str(&format!(
                    "\nRunner `{}`{lost} · no disk report yet\n",
                    runner.runner
                ));
                continue;
            }
        }
        render_block(
            &mut out,
            &runner.filesystems,
            &runner.runs,
            runner.measured_at.as_deref(),
            &thresholds,
            "Runs: not measured yet (the Runner measures them every 5 minutes)",
        );
    }
    out
}

/// `secs` seconds ago, in the largest whole unit.
fn ago(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs} s ago"),
        60..=3599 => format!("{} min ago", secs / 60),
        _ => format!("{} h ago", secs / 3600),
    }
}

/// One Runner's filesystems, then its Runs, largest first.
fn render_block(
    out: &mut String,
    filesystems: &[DiskFilesystem],
    runs: &[RunFootprint],
    measured_at: Option<&str>,
    thresholds: &str,
    not_measured: &str,
) {
    for fs in filesystems {
        out.push_str(&format!(
            "{}  {}  {:.1} % used · {} free of {}  {thresholds}\n",
            fs.mount,
            level_label(fs.level),
            fs.used_pct,
            human_bytes(fs.available_bytes),
            human_bytes(fs.total_bytes),
        ));
    }
    match measured_at {
        None => {
            out.push_str(not_measured);
            out.push('\n');
        }
        Some(at) if runs.is_empty() => out.push_str(&format!("Runs measured at {at}: none\n")),
        Some(at) => {
            out.push_str(&format!("Runs measured at {at} (largest first):\n"));
            // Pad the variable-width columns to their widest value, so the
            // repository column lines up whatever the pipeline names.
            let id_w = runs
                .iter()
                .map(|r| r.run_id.chars().count())
                .max()
                .unwrap_or(0);
            let pipe_w = runs
                .iter()
                .map(|r| r.pipeline_name.chars().count())
                .max()
                .unwrap_or(0);
            for r in runs {
                out.push_str(&format!(
                    "  {:>9}  caches {:>9}  {:<13}  {:<id_w$}  {:<pipe_w$}  {}\n",
                    human_bytes(r.footprint_bytes),
                    human_bytes(r.build_cache_bytes),
                    reap_status_label(&r.status),
                    r.run_id,
                    r.pipeline_name,
                    repo_label(&r.effective_repo),
                ));
            }
        }
    }
}

/// The repository column: a Run sans dépôt (CORE-383) says it has none.
fn repo_label(effective_repo: &str) -> &str {
    if effective_repo.is_empty() {
        "(no repository)"
    } else {
        effective_repo
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::disk_health::DiskThresholds;
    use crate::domain::state::RunStatus;

    const GB: u64 = 1024 * 1024 * 1024;

    fn full() -> DiskHealth {
        DiskHealth {
            level: DiskLevel::Critical,
            thresholds: DiskThresholds::default(),
            filesystems: Some(vec![DiskFilesystem {
                mount: "/mnt/pdo-data".into(),
                total_bytes: 300 * GB,
                available_bytes: 25 * GB,
                used_pct: 91.7,
                level: DiskLevel::Critical,
            }]),
            runs: Some(vec![RunFootprint {
                run_id: "20261201-1-abc".into(),
                pipeline_name: "auto-implement-loop".into(),
                status: RunStatus::Completed,
                effective_repo: "/repos/acogni-driver".into(),
                footprint_bytes: 50 * GB,
                build_cache_bytes: 48 * GB,
            }]),
            measured_at: Some("2026-12-01T15:40:00.000Z".into()),
            runners: None,
        }
    }

    #[test]
    fn the_text_has_the_mount_line_and_one_line_per_run() {
        let text = render_disk(&full());
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[0],
            "/mnt/pdo-data  CRITICAL  91.7 % used · 25.0 GB free of 300.0 GB  (warn 80 %, critical 90 %)"
        );
        assert_eq!(
            lines[1],
            "Runs measured at 2026-12-01T15:40:00.000Z (largest first):"
        );
        assert!(lines[2].contains("50.0 GB"), "{}", lines[2]);
        assert!(lines[2].contains("caches   48.0 GB"), "{}", lines[2]);
        assert!(lines[2].contains("completed"), "{}", lines[2]);
        assert!(lines[2].contains("20261201-1-abc  auto-implement-loop  /repos/acogni-driver"));
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn a_run_without_repository_says_so_in_the_repository_column() {
        let mut health = full();
        health.runs.as_mut().unwrap()[0].effective_repo = String::new();
        let text = render_disk(&health);
        assert!(
            text.lines()
                .nth(2)
                .unwrap()
                .ends_with("auto-implement-loop  (no repository)"),
            "{text}"
        );
    }

    #[test]
    fn the_repository_column_lines_up_whatever_the_pipeline_names() {
        let mut health = full();
        let mut short = health.runs.as_ref().unwrap()[0].clone();
        short.run_id = "20261201-2-def".into();
        short.pipeline_name = "fp-live".into();
        short.effective_repo = "/repos/other".into();
        health.runs.as_mut().unwrap().push(short);
        let text = render_disk(&health);
        let lines: Vec<&str> = text.lines().collect();
        let col = |line: &str, needle: &str| line.find(needle).unwrap();
        assert_eq!(
            col(lines[2], "/repos/acogni-driver"),
            col(lines[3], "/repos/other"),
            "{text}"
        );
    }

    #[test]
    fn before_a_measurement_the_text_says_so() {
        let mut health = full();
        health.measured_at = None;
        health.runs = Some(Vec::new());
        assert!(render_disk(&health).contains("Runs: not measured yet"));
    }

    #[test]
    fn the_reduced_form_prints_the_level_alone() {
        let mut health = full();
        health.filesystems = None;
        health.runs = None;
        let text = render_disk(&health);
        assert!(text.starts_with("Disk CRITICAL  (warn 80 %, critical 90 %)\n"));
        assert!(!text.contains("GB"));
    }

    fn with_a_provided_runner(age_secs: Option<u64>) -> DiskHealth {
        let mut health = full();
        let mut runs = health.runs.clone().unwrap();
        runs[0].footprint_bytes = 2 * GB;
        runs[0].build_cache_bytes = 0;
        health.runners = Some(vec![
            RunnerDiskHealth {
                runner: "embedded".into(),
                embedded: true,
                lost: false,
                level: DiskLevel::Critical,
                filesystems: health.filesystems.clone().unwrap(),
                runs: health.runs.clone().unwrap(),
                measured_at: health.measured_at.clone(),
                age_secs: Some(0),
            },
            RunnerDiskHealth {
                runner: "Test Runner".into(),
                embedded: false,
                lost: false,
                level: DiskLevel::Ok,
                filesystems: vec![DiskFilesystem {
                    mount: "/".into(),
                    total_bytes: 100 * GB,
                    available_bytes: 60 * GB,
                    used_pct: 40.0,
                    level: DiskLevel::Ok,
                }],
                runs,
                measured_at: Some("2026-12-01T15:41:00.000Z".into()),
                age_secs,
            },
        ]);
        health
    }

    #[test]
    fn each_provided_runner_has_its_block_after_the_embedded_one() {
        let text = render_disk(&with_a_provided_runner(Some(3)));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "Disk CRITICAL, worst of 2 Runner(s)");
        assert_eq!(lines[2], "Runner embedded (this daemon)");
        assert!(lines[3].starts_with("/mnt/pdo-data  CRITICAL"), "{text}");
        assert_eq!(lines[6], "");
        assert_eq!(lines[7], "Runner `Test Runner` · reported 3 s ago");
        assert!(lines[8].starts_with("/  OK  40.0 % used · 60.0 GB free of 100.0 GB"));
        assert_eq!(
            lines[9],
            "Runs measured at 2026-12-01T15:41:00.000Z (largest first):"
        );
        assert!(lines[10].contains("2.0 GB") && lines[10].contains("20261201-1-abc"));
        assert_eq!(lines.len(), 11, "{text}");
    }

    #[test]
    fn a_provided_runner_without_report_says_so() {
        let text = render_disk(&with_a_provided_runner(None));
        assert!(
            text.ends_with("Runner `Test Runner` · no disk report yet\n"),
            "{text}"
        );
    }

    #[test]
    fn the_age_reads_in_its_largest_unit() {
        assert_eq!(ago(59), "59 s ago");
        assert_eq!(ago(125), "2 min ago");
        assert_eq!(ago(7200), "2 h ago");
    }
}
