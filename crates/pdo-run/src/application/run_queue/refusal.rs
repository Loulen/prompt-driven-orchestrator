//! How a Run no Runner takes reads: the answer to a refused creation, and the
//! sentence of a Run that could not go to its Runner.

use axum::http::StatusCode;
use pdo_extension_api::AssignmentRefusal;
use pdo_kernel::extension_host::GitRefusal;
use tracing::info;

use crate::application::create_run::target::Refusal;

/// The machine code of a refused creation: by the Runner provider, or by a
/// remote that refused the credentials it needed.
pub const RUN_REFUSED: &str = "run_refused";

/// The `refusal.code` of a creation a remote refused the credentials of
/// (CORE-444): its clone, the push of its branch.
pub const GIT_CREDENTIALS_REFUSED: &str = "git_credentials_refused";

/// The answer to a creation the provider refused: `409`, its sentence, its
/// code, and the provider's own code, reason and remedy. Nothing of the Run
/// exists yet.
pub(crate) fn refused(run_id: &str, refusal: &AssignmentRefusal) -> Refusal {
    info!(
        "run {run_id} refused ({}): {}",
        refusal.code, refusal.reason
    );
    refusal_answer(refusal)
}

/// The `409` of `refusal`, for a Run refused before it has an id.
pub(crate) fn refusal_answer(refusal: &AssignmentRefusal) -> Refusal {
    (
        StatusCode::CONFLICT,
        serde_json::json!({
            "error": refused_sentence(refusal),
            "code": RUN_REFUSED,
            "refusal": {
                "code": refusal.code,
                "reason": refusal.reason,
                "remedy": refusal.remedy,
            },
        }),
    )
}

/// The answer to a creation a remote refused the credentials of (CORE-444):
/// the `409` of [`refused`], its code [`GIT_CREDENTIALS_REFUSED`], whose
/// credentials which host refused and the remedy. Nothing of the Run exists.
pub(crate) fn git_refused(run_id: &str, refusal: &GitRefusal) -> Refusal {
    refused(
        run_id,
        &AssignmentRefusal::new(GIT_CREDENTIALS_REFUSED, &refusal.reason)
            .with_remedy(&refusal.remedy),
    )
}

/// The lead of a refusal's sentence, before its reason.
pub const REFUSED_LEAD: &str = "The Run is refused: ";

/// How a refusal reads in one sentence: its lead, its reason, then its remedy.
pub fn refused_sentence(refusal: &AssignmentRefusal) -> String {
    format!(
        "{REFUSED_LEAD}{}",
        refusal_text(&refusal.reason, refusal.remedy.as_deref())
    )
}

/// A refusal's reason then its remedy, without the lead: one full stop
/// between them, whether the reason ends with one or not.
pub fn refusal_text(reason: &str, remedy: Option<&str>) -> String {
    let reason = reason.trim();
    match remedy.map(str::trim).filter(|r| !r.is_empty()) {
        Some(remedy) => {
            let stop = if reason.ends_with(['.', '!', '?']) {
                ""
            } else {
                "."
            };
            format!("{reason}{stop} {remedy}")
        }
        None => reason.to_string(),
    }
}

/// Why a Run could not go to its provided Runner, in one sentence: a remote
/// that refused the credentials of its clone or its push is named as the
/// refused creation names it (CORE-444); any other failure says its chain.
pub fn failure_sentence(error: &anyhow::Error) -> String {
    match error.downcast_ref::<GitRefusal>() {
        Some(refusal) => refused_sentence(
            &AssignmentRefusal::new(GIT_CREDENTIALS_REFUSED, &refusal.reason)
                .with_remedy(&refusal.remedy),
        ),
        None => format!("{error:#}"),
    }
}

/// The payload of the `RunFailed` of a Run whose preparation failed with
/// `error` (CORE-442): its sentence as `reason`, then, for a remote that
/// refused the credentials, its `cause`, `remedy` and `code` apart.
pub fn failure_payload(error: &anyhow::Error) -> serde_json::Value {
    let reason = failure_sentence(error);
    match error.downcast_ref::<GitRefusal>() {
        Some(refusal) => serde_json::json!({
            "reason": reason,
            "cause": refusal.reason,
            "remedy": refusal.remedy,
            "code": GIT_CREDENTIALS_REFUSED,
        }),
        None => serde_json::json!({ "reason": reason }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_says_its_reason_and_its_remedy() {
        let refusal = AssignmentRefusal::new("no_runner", "this harness is on no Runner")
            .with_remedy("Ask an Administrator to install it on a Runner.");
        let (status, body) = refused("r1", &refusal);
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["code"], RUN_REFUSED);
        assert_eq!(body["refusal"]["code"], "no_runner");
        assert_eq!(
            body["error"],
            "The Run is refused: this harness is on no Runner. \
             Ask an Administrator to install it on a Runner."
        );
        assert_eq!(
            refused_sentence(&AssignmentRefusal::new("x", "nobody")),
            "The Run is refused: nobody"
        );
    }

    #[test]
    fn a_refused_clone_is_a_refused_run_naming_whose_credentials() {
        let refusal = pdo_kernel::extension_host::GitCredentials::daemon()
            .with_hint(Some("Store a token in your profile.".into()))
            .refused_run("git.example.com", "cloning https://git.example.com/lib.git");
        let (status, body) = git_refused("r1", &refusal);
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(body["code"], RUN_REFUSED);
        assert_eq!(body["refusal"]["code"], GIT_CREDENTIALS_REFUSED);
        assert_eq!(
            body["error"],
            "The Run is refused: the daemon's git credentials were refused for \
             git.example.com while cloning https://git.example.com/lib.git. \
             Store a token in your profile."
        );
    }

    #[test]
    fn a_failed_preparation_says_the_cause_and_the_remedy_of_a_refused_clone_apart() {
        let refusal = pdo_kernel::extension_host::GitCredentials::daemon()
            .with_hint(Some("Store a token in your profile.".into()))
            .refused_run("git.example.com", "cloning https://git.example.com/lib.git");
        let payload = failure_payload(&anyhow::Error::new(refusal.clone()));
        assert_eq!(payload["code"], GIT_CREDENTIALS_REFUSED);
        assert_eq!(payload["cause"], refusal.reason.as_str());
        assert_eq!(payload["remedy"], "Store a token in your profile.");
        assert!(payload["reason"]
            .as_str()
            .unwrap()
            .starts_with(REFUSED_LEAD));

        let payload = failure_payload(&anyhow::anyhow!("the Runner could not take the Run"));
        assert_eq!(
            payload,
            serde_json::json!({ "reason": "the Runner could not take the Run" })
        );
    }

    #[test]
    fn a_reason_that_ends_with_a_full_stop_gets_no_second_one() {
        let refusal =
            AssignmentRefusal::new("full", "every Runner is full.").with_remedy("Free a place.");
        assert_eq!(
            refused_sentence(&refusal),
            "The Run is refused: every Runner is full. Free a place."
        );
        assert_eq!(
            refused("r1", &refusal).1["error"],
            "The Run is refused: every Runner is full. Free a place."
        );
        assert_eq!(
            refusal_text("is it full?", Some("Wait.")),
            "is it full? Wait."
        );
        assert_eq!(refusal_text("full.", None), "full.");
    }
}
