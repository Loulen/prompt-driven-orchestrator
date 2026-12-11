//! The **Capacité** a provider of Runners gives
//! ([`RunnerProvider::capacity`](crate::RunnerProvider::capacity)): how many
//! Runs hold a place, on how many places, how many wait for one, how many of
//! its Runners are lost, and one line per Runner. The core shows it in the
//! status bar's gauge instead of the sessions of the daemon's machine
//! (`GET /sessions` relays it as `capacity`); the provider signals a change
//! with [`Host::runner_capacity_changed`](crate::Host::runner_capacity_changed).
//!
//! Every number counts **Runs**. The core reads nothing into them: it shows
//! them as the provider gives them (`busy` may pass `places` for a moment,
//! while a Runner drains).

use serde::{Deserialize, Serialize};

/// The Capacité of a provider's Runners, as the status bar shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[non_exhaustive]
pub struct RunnerCapacity {
    /// The Runs that hold a place, on whatever Runner (one lost or draining
    /// included).
    pub busy: u32,
    /// The places of the Runners that take Runs.
    pub places: u32,
    /// The Runs that wait for a place.
    pub waiting: u32,
    /// The Runners lost.
    pub lost: u32,
    /// Where a click on the gauge goes (a deep link of the app, `#/ext/…`),
    /// if anywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub link: Option<String>,
    /// Why Runs wait while places look free, when only some Runners can
    /// carry them (« only the embedded Runner can carry them »), shown after
    /// the count of the waiting Runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts", ts(optional))]
    pub waiting_note: Option<String>,
    /// One line per Runner, in the order to show them.
    #[serde(default)]
    pub runners: Vec<RunnerCapacityLine>,
}

impl RunnerCapacity {
    /// `busy` Runs on `places` places, nothing waiting, nothing lost.
    pub fn new(busy: u32, places: u32) -> Self {
        Self {
            busy,
            places,
            ..Self::default()
        }
    }

    pub fn with_waiting(mut self, waiting: u32, note: Option<String>) -> Self {
        self.waiting = waiting;
        self.waiting_note = note;
        self
    }

    pub fn with_lost(mut self, lost: u32) -> Self {
        self.lost = lost;
        self
    }

    pub fn with_link(mut self, link: impl Into<String>) -> Self {
        self.link = Some(link.into());
        self
    }

    pub fn with_runner(mut self, runner: RunnerCapacityLine) -> Self {
        self.runners.push(runner);
        self
    }
}

/// One Runner of the Capacité: its name, its state as people read it, the
/// tone of that state and its Runs on its places.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[non_exhaustive]
pub struct RunnerCapacityLine {
    pub name: String,
    /// A readable label (« Connected », « Lost », « Draining »).
    pub state: String,
    /// The colour of its mark.
    pub tone: RunnerCapacityTone,
    /// The Runs that hold a place on it.
    pub busy: u32,
    /// Its places; `None` when it takes no Run (lost, draining, set not to).
    #[serde(default)]
    pub places: Option<u32>,
}

impl RunnerCapacityLine {
    pub fn new(
        name: impl Into<String>,
        state: impl Into<String>,
        tone: RunnerCapacityTone,
        busy: u32,
        places: Option<u32>,
    ) -> Self {
        Self {
            name: name.into(),
            state: state.into(),
            tone,
            busy,
            places,
        }
    }
}

/// The colour of a Runner's state, among the core's state colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum RunnerCapacityTone {
    /// It takes Runs (green).
    Done,
    /// It is busy with something else than Runs, a Drain (blue).
    Running,
    /// It is lost (red).
    Failed,
    /// It takes no Run (grey).
    Skipped,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capacity_round_trips_as_json_with_its_lines() {
        let capacity = RunnerCapacity::new(7, 23)
            .with_waiting(2, Some("only one Runner can carry them".into()))
            .with_lost(1)
            .with_link("#/ext/x/settings/page")
            .with_runner(RunnerCapacityLine::new(
                "r1",
                "Lost",
                RunnerCapacityTone::Failed,
                1,
                None,
            ));
        let json = serde_json::to_value(&capacity).unwrap();
        assert_eq!(json["runners"][0]["tone"], "failed");
        assert_eq!(json["runners"][0]["places"], serde_json::Value::Null);
        assert_eq!(json["waiting_note"], "only one Runner can carry them");
        assert_eq!(
            serde_json::from_value::<RunnerCapacity>(json).unwrap(),
            capacity
        );
    }

    #[test]
    fn a_capacity_leaves_out_the_link_and_the_note_it_does_not_give() {
        let json = serde_json::to_value(RunnerCapacity::new(1, 3).with_waiting(1, None)).unwrap();
        let fields = json.as_object().unwrap();
        assert!(!fields.contains_key("link"), "{json}");
        assert!(!fields.contains_key("waiting_note"), "{json}");
    }

    #[test]
    fn a_capacity_without_its_optional_fields_reads() {
        let read: RunnerCapacity =
            serde_json::from_str(r#"{"busy":1,"places":3,"waiting":0,"lost":0}"#).unwrap();
        assert_eq!(read, RunnerCapacity::new(1, 3));
    }
}
