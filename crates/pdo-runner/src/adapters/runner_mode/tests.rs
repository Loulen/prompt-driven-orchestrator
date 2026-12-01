use std::time::Duration;

use pdo_extension_api::RunnerModeArgs;

use super::RunnerModeOptions;

fn args(list: &[&str]) -> RunnerModeArgs {
    RunnerModeArgs::new(list.iter().map(|s| s.to_string()).collect())
}

#[test]
fn the_options_of_pdo_runner_are_read_from_its_command_line() {
    let options = RunnerModeOptions::from_args(&args(&[
        "--root",
        "/r",
        "--name=r1",
        "--heartbeat-ms",
        "200",
        "--tmux-cmd",
        "exec true",
        "--connect",
        "127.0.0.1:1",
    ]))
    .unwrap();
    assert_eq!(options.root, std::path::PathBuf::from("/r"));
    assert_eq!(options.name, "r1");
    assert_eq!(options.heartbeat, Duration::from_millis(200));
    assert_eq!(options.resend, Duration::from_millis(15_000));
    assert_eq!(options.tmux_cmd_override.as_deref(), Some("exec true"));
}

#[test]
fn a_duration_that_is_no_number_is_refused_naming_it() {
    let err =
        RunnerModeOptions::from_args(&args(&["--root", "/r", "--resend-ms", "soon"])).unwrap_err();
    assert!(err.to_string().contains("--resend-ms"), "{err}");
}

#[tokio::test]
async fn without_a_transport_pdo_runner_refuses_to_start() {
    let dir = tempfile::tempdir().unwrap();
    let options =
        RunnerModeOptions::from_args(&args(&["--root", &dir.path().to_string_lossy()])).unwrap();
    let err = super::serve(options, |_| None).await.unwrap_err();
    assert!(err.to_string().contains("runner_transport"), "{err}");
}

struct Mute;

impl pdo_extension_api::FrameLink for Mute {
    fn send(
        &self,
        _frame: pdo_extension_api::RunnerFrame,
    ) -> Result<(), pdo_extension_api::LinkDown> {
        Ok(())
    }
}

#[tokio::test]
async fn a_closed_link_is_opened_again_and_the_runner_stops_only_when_it_cannot_be() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let dir = tempfile::tempdir().unwrap();
    let options = RunnerModeOptions::from_args(&args(&[
        "--root",
        &dir.path().to_string_lossy(),
        "--reconnect-ms",
        "300",
    ]))
    .unwrap();
    let opened = Arc::new(AtomicUsize::new(0));
    let counter = opened.clone();
    super::serve(options, move |inbound| {
        // Two links, each closed by the daemon's side at once; then none.
        if counter.fetch_add(1, Ordering::SeqCst) >= 2 {
            return None;
        }
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            inbound.closed("the daemon went away");
        });
        Some(Box::new(Mute) as Box<dyn pdo_extension_api::FrameLink>)
    })
    .await
    .unwrap();
    assert!(
        opened.load(Ordering::SeqCst) >= 3,
        "linked twice, then tried again"
    );
}
