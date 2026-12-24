//! The isolation of a Run, folded from the payload that froze it: its
//! `RunStarted`, or the `RunAssigned` that placed it on the embedded Runner
//! when a Plancher imposé raised its mode there.

use tracing::warn;

use crate::domain::state::{RunState, SandboxMode, LEGACY_SANDBOX_TOKENS};

pub(super) fn freeze(state: &mut RunState, payload: &serde_json::Value) {
    // #407: isolation mode, projected once and never mutated. Absent
    // (or malformed) → the `Off` default (host path). Never panics —
    // this applier runs before the transition guard.
    match payload.get("sandbox") {
        None => {}
        // #426/#432: the two pre-rename tokens are mapped to `Off` + a
        // `warn!` BEFORE `parse` sees them — `parse` is syntactic now and
        // would happily read `copy` as a profile name, turning a Run that
        // predates the rename into a hard `RunFailed`. Only the payload
        // arm keeps this compatibility; the tiers a user can still type
        // (instance default, Trigger) fail loud by design (ADR-0031 §7).
        Some(raw)
            if raw
                .as_str()
                .is_some_and(|s| LEGACY_SANDBOX_TOKENS.contains(&s.trim())) =>
        {
            warn!(
                "run_started carries the pre-#426 `sandbox` token ({raw}); \
                 projecting `off` (host path). `copy`/`pure` were renamed to \
                 `full`/`minimal` in #426, without alias."
            )
        }
        Some(raw) => match serde_json::from_value::<SandboxMode>(raw.clone()) {
            Ok(sandbox) => {
                state.affectation.off_chosen = sandbox.is_off();
                state.sandbox = sandbox;
            }
            // A blank / non-string value. The degradation goes toward LESS
            // isolation (`Off` → host bash in `run-shell`, `cleanup_run`
            // skipping `merge_back`/`teardown`, cost reading the wrong
            // transcripts root). Silent is not an option: ADR-0030 pt 4
            // forbids an unlogged host fallback.
            Err(_) => warn!(
                "run_started carries an unreadable `sandbox` value ({raw}); \
                 projecting `off` (host path)."
            ),
        },
    }
    // #432 (ADR-0031 §6): the sibling FROZEN entry list. Written together
    // with `sandbox` or not at all, so an absent key on a `sandbox` payload
    // can only mean "created by a pre-profiles daemon" — which the prep
    // resolves (virtual default) or fails (user profile), per its own
    // decision table. A present-but-unreadable value is kept verbatim in
    // `sandbox_raw_errors.entries` so the prep can name it: re-resolving
    // would silently change what the already-spawned nodes saw.
    match payload.get("sandbox_entries") {
        None => {}
        Some(raw) => match serde_json::from_value::<Vec<String>>(raw.clone()) {
            Ok(entries) => state.sandbox_entries = Some(entries),
            Err(_) => {
                state.sandbox_raw_errors.entries = Some(raw.to_string());
                warn!(
                    "run_started carries an unreadable `sandbox_entries` value \
                     ({raw}); the sandbox prep will fail this Run loud rather \
                     than re-resolve a different list."
                );
            }
        },
    }
    // #468 (ADR-0031 §8): the sibling FROZEN env. Absent means "no profile
    // env" — indistinguishable from an empty map by construction, so unlike
    // `sandbox_entries` there is no legacy arm to re-resolve. A present-but-
    // unreadable value is kept verbatim so the prep can name it.
    //
    // The `warn!` names the KEY and the shape, never the values: a client token
    // in the systemd journal is an incident, and the journal outlives the Run.
    // `raw` here is the whole malformed value, which is why the arm below is the
    // one exception — it fires only on a payload that is NOT a string map, i.e.
    // one that cannot be carrying the user's values in the first place.
    match payload.get("sandbox_env") {
        None => {}
        Some(raw) => {
            match serde_json::from_value::<std::collections::BTreeMap<String, String>>(raw.clone())
            {
                Ok(env) => state.sandbox_env = Some(env),
                Err(_) => {
                    state.sandbox_raw_errors.env = Some(raw.to_string());
                    warn!(
                        "run_started carries an unreadable `sandbox_env` value \
                     (not a map of strings); the sandbox prep will fail this Run \
                     loud rather than pose a different environment than the \
                     nodes that already launched saw."
                    );
                }
            }
        }
    }
    // #467 (ADR-0031 §9): the third sibling, the FROZEN image source. Same shape as
    // the env — absent means "the profile posed none", so the instance-wide setting
    // decides and there is no legacy arm to re-resolve. A present-but-unreadable
    // value is kept verbatim so the prep can name it: degrading to "no image source"
    // would silently start the container in a DIFFERENT image than the nodes that
    // already launched ran in. The `warn!` may carry the raw value — an image ref is
    // not a secret, unlike an env value, and this arm only fires on a payload that is
    // not a valid image source in the first place.
    match payload.get("sandbox_image") {
        None => {}
        Some(raw) => {
            match serde_json::from_value::<pdo_sandbox::domain::image::ProfileImage>(raw.clone()) {
                Ok(image) => state.sandbox_image = Some(image),
                Err(e) => {
                    state.sandbox_raw_errors.image = Some(raw.to_string());
                    warn!(
                        "run_started carries an unreadable `sandbox_image` value \
                         ({raw}): {e}; the sandbox prep will fail this Run loud \
                         rather than start it in a different image than the nodes \
                         that already launched ran in."
                    );
                }
            }
        }
    }
    state.affectation.sandbox_imposed_by = payload
        .get("sandbox_imposed_by")
        .and_then(|raw| serde_json::from_value(raw.clone()).ok());
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::domain::event::{Event, EventKind};
    use crate::domain::projection::project;
    use crate::domain::state::{RunState, SandboxMode};

    fn run(events: Vec<(EventKind, serde_json::Value)>) -> RunState {
        let events: Vec<Event> = events
            .into_iter()
            .map(|(kind, payload)| Event {
                id: None,
                run_id: "run-1".into(),
                ts: "2026-12-24T00:00:00Z".into(),
                kind,
                node_id: None,
                iter: None,
                payload: Some(payload),
            })
            .collect();
        project(&events).unwrap()
    }

    fn started(sandbox: Option<&str>) -> (EventKind, serde_json::Value) {
        let mut payload = json!({ "pipeline_name": "p", "graph": { "nodes": [], "edges": [] } });
        if let Some(sandbox) = sandbox {
            payload["sandbox"] = json!(sandbox);
        }
        (EventKind::RunStarted, payload)
    }

    #[test]
    fn an_off_written_was_chosen_and_an_absent_one_was_not() {
        let chosen = run(vec![started(Some("off"))]);
        assert!(chosen.affectation.off_chosen);
        assert_eq!(chosen.sandbox, SandboxMode::Off);
        let unchosen = run(vec![started(None)]);
        assert!(!unchosen.affectation.off_chosen);
        assert_eq!(unchosen.sandbox, SandboxMode::Off);
    }

    #[test]
    fn leaving_the_queue_raised_freezes_the_isolation_and_who_imposed_it() {
        let waited = (EventKind::RunWaitingForRunner, json!({}));
        let raised = run(vec![
            started(None),
            waited.clone(),
            (
                EventKind::RunAssigned,
                json!({
                    "runner": null,
                    "waited": true,
                    "sandbox": "full",
                    "sandbox_entries": [".claude"],
                    "sandbox_env": { "MODE": "x" },
                    "sandbox_imposed_by": ["Guard"],
                }),
            ),
        ]);
        assert_eq!(raised.sandbox, SandboxMode::Profile("full".into()));
        assert_eq!(raised.sandbox_entries, Some(vec![".claude".into()]));
        assert_eq!(raised.sandbox_env.unwrap()["MODE"], "x");
        assert_eq!(
            raised.affectation.sandbox_imposed_by,
            Some(vec!["Guard".to_string()])
        );

        // An Affectation that raises nothing leaves the `RunStarted`'s.
        let kept = run(vec![
            started(Some("off")),
            waited,
            (EventKind::RunAssigned, json!({ "runner": "r1" })),
        ]);
        assert_eq!(kept.sandbox, SandboxMode::Off);
        assert!(kept.affectation.off_chosen);
        assert_eq!(kept.affectation.sandbox_imposed_by, None);
    }
}
