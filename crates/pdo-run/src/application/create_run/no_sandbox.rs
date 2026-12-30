//! A Run that asks for a Sandbox while no Runner gives one
//! ([`RunnerProvider::no_sandbox`](pdo_extension_api::RunnerProvider::no_sandbox)):
//! refused before its Affectation is asked, its refusal naming where the
//! choice comes from and what to change.

use pdo_extension_api::AssignmentRefusal;
use pdo_runner::application::registry::RunnerRegistry;

use super::request::CreateRunRequest;
use super::target::Refusal;
use crate::application::run_queue::refused;
use crate::domain::state::SandboxMode;

/// The `refusal.code` of a Run that asks for a Sandbox no Runner gives.
pub const NO_SANDBOX: &str = "no_sandbox";

/// Who chose the Sandbox of a new Run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChosenBy {
    Run,
    Trigger,
    Instance,
}

impl ChosenBy {
    /// As the creation resolves the mode: its own choice, a fire's being its
    /// Trigger's, else the default of the instance.
    fn of(req: &CreateRunRequest) -> Self {
        match (&req.sandbox, &req.triggered_by) {
            (None, _) => Self::Instance,
            (Some(_), Some(_)) => Self::Trigger,
            (Some(_), None) => Self::Run,
        }
    }

    fn asks(self) -> &'static str {
        match self {
            Self::Run => "This Run asks",
            Self::Trigger => "This Trigger asks",
            Self::Instance => "The default of the instance asks",
        }
    }

    fn remedy(self, fired: bool) -> &'static str {
        match self {
            Self::Run | Self::Trigger => "Set its Sandbox to « Off ».",
            Self::Instance if fired => {
                "Set the Sandbox of this Trigger to « Off », or change that default in \
                 Settings › Sandbox & worktrees."
            }
            Self::Instance => {
                "Set the Sandbox of this Run to « Off », or change that default in \
                 Settings › Sandbox & worktrees."
            }
        }
    }
}

/// Refuse the Run `run_id` when it is to run in the Sandbox `mode` and no
/// Runner gives one.
pub(super) fn check(
    runners: &RunnerRegistry,
    run_id: &str,
    req: &CreateRunRequest,
    mode: &SandboxMode,
) -> Result<(), Refusal> {
    let Some(profile) = mode.profile() else {
        return Ok(());
    };
    match runners.no_sandbox() {
        Some(why) => Err(refused(
            run_id,
            &refusal(ChosenBy::of(req), profile, &why, req.triggered_by.is_some()),
        )),
        None => Ok(()),
    }
}

fn refusal(by: ChosenBy, profile: &str, why: &str, fired: bool) -> AssignmentRefusal {
    AssignmentRefusal::new(
        NO_SANDBOX,
        format!("{} for a Sandbox ({profile}), and {why}.", by.asks()),
    )
    .with_remedy(by.remedy(fired))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(sandbox: Option<&str>, trigger: Option<&str>) -> ChosenBy {
        let mut req: CreateRunRequest =
            serde_json::from_value(serde_json::json!({ "pipeline": "p", "input": "" })).unwrap();
        req.sandbox = sandbox.and_then(SandboxMode::parse);
        req.triggered_by = trigger.map(String::from);
        ChosenBy::of(&req)
    }

    #[test]
    fn the_choice_comes_from_the_run_its_trigger_or_the_instance() {
        assert_eq!(asked(Some("full"), None), ChosenBy::Run);
        assert_eq!(asked(Some("full"), Some("t1")), ChosenBy::Trigger);
        assert_eq!(asked(None, None), ChosenBy::Instance);
        assert_eq!(asked(None, Some("t1")), ChosenBy::Instance);
    }

    #[test]
    fn the_refusal_names_the_choice_and_what_to_change() {
        let said = |by, fired| {
            let refusal = refusal(by, "minimal", "no Runner here gives one", fired);
            assert_eq!(refusal.code, NO_SANDBOX);
            (refusal.reason, refusal.remedy.unwrap())
        };
        let (reason, remedy) = said(ChosenBy::Trigger, true);
        assert_eq!(
            reason,
            "This Trigger asks for a Sandbox (minimal), and no Runner here gives one."
        );
        assert_eq!(remedy, "Set its Sandbox to « Off ».");
        let (reason, remedy) = said(ChosenBy::Instance, false);
        assert_eq!(
            reason,
            "The default of the instance asks for a Sandbox (minimal), and no Runner here gives one."
        );
        assert!(remedy.starts_with("Set the Sandbox of this Run to « Off »"));
        let (_, remedy) = said(ChosenBy::Instance, true);
        assert!(remedy.starts_with("Set the Sandbox of this Trigger to « Off »"));
    }
}
