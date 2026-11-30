//! The decision side's ledger of the reliable events it applied: the second
//! copy of one is acknowledged and dropped, and the end of a superseded
//! Tentative never touches the newer one.

use std::collections::{HashMap, HashSet};

use crate::domain::contract::AttemptKey;

/// What the decision side does with a reliable event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// First copy: apply it, then acknowledge it.
    Fresh,
    /// Already applied: acknowledge it, apply nothing.
    Duplicate,
    /// About a Tentative a newer one replaced: acknowledge it, apply nothing,
    /// log it.
    Stale,
}

/// The reliable events applied so far, by kind and Tentative, and the newest
/// attempt of each iteration.
///
/// The ledger is the fast path, in memory: the durable deduplication is the
/// event log, which the decision side consults through `already_applied` when
/// the ledger does not know a Tentative (after a restart of the daemon).
#[derive(Debug, Default)]
pub struct DeliveryLedger {
    applied: HashSet<(&'static str, AttemptKey)>,
    newest: HashMap<(String, String, i64), u32>,
}

impl DeliveryLedger {
    /// Note that `key` was launched: an end of an older attempt of the same
    /// iteration becomes [`Admission::Stale`].
    pub fn launched(&mut self, key: &AttemptKey) {
        let slot = self
            .newest
            .entry((key.run_id.clone(), key.node_id.clone(), key.iter))
            .or_insert(key.attempt);
        *slot = (*slot).max(key.attempt);
    }

    /// Rule on one reliable event without recording it: the caller records it
    /// with [`Self::record`] once its effect is durable (the decision side's
    /// completion records a Fin de nœud only once the node is settled).
    pub fn rule(
        &mut self,
        kind: &'static str,
        key: &AttemptKey,
        already_applied: impl FnOnce() -> bool,
    ) -> Admission {
        if let Some(newest) = self
            .newest
            .get(&(key.run_id.clone(), key.node_id.clone(), key.iter))
        {
            if key.attempt < *newest {
                return Admission::Stale;
            }
        }
        if self.applied.contains(&(kind, key.clone())) || already_applied() {
            return Admission::Duplicate;
        }
        Admission::Fresh
    }

    /// Record that the event of kind `kind` about `key` is applied.
    pub fn record(&mut self, kind: &'static str, key: &AttemptKey) {
        self.applied.insert((kind, key.clone()));
        self.launched(key);
    }

    /// Rule on one reliable event of kind `kind` about `key`.
    /// `already_applied` answers from the durable log for a Tentative the
    /// ledger has not seen.
    pub fn accept(
        &mut self,
        kind: &'static str,
        key: &AttemptKey,
        already_applied: impl FnOnce() -> bool,
    ) -> Admission {
        let admission = self.rule(kind, key, already_applied);
        if admission != Admission::Stale {
            self.record(kind, key);
        }
        admission
    }

    /// Forget a Run (archived, forgotten): its Tentatives never come back.
    pub fn forget_run(&mut self, run_id: &str) {
        self.applied.retain(|(_, k)| k.run_id != run_id);
        self.newest.retain(|(r, _, _), _| r != run_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(attempt: u32) -> AttemptKey {
        AttemptKey::new("r", "n", 1, attempt)
    }

    #[test]
    fn the_second_copy_of_a_node_end_is_a_duplicate() {
        let mut ledger = DeliveryLedger::default();
        assert_eq!(
            ledger.accept("node_ended", &key(1), || false),
            Admission::Fresh
        );
        assert_eq!(
            ledger.accept("node_ended", &key(1), || false),
            Admission::Duplicate
        );
    }

    #[test]
    fn the_end_of_attempt_one_after_attempt_two_started_is_stale() {
        let mut ledger = DeliveryLedger::default();
        ledger.launched(&key(2));
        assert_eq!(
            ledger.accept("node_ended", &key(1), || false),
            Admission::Stale
        );
        assert_eq!(
            ledger.accept("node_ended", &key(2), || false),
            Admission::Fresh
        );
    }

    #[test]
    fn the_durable_log_answers_for_a_tentative_the_ledger_never_saw() {
        let mut ledger = DeliveryLedger::default();
        assert_eq!(
            ledger.accept("node_ended", &key(1), || true),
            Admission::Duplicate
        );
        // And the ledger remembers it without asking again.
        assert_eq!(
            ledger.accept("node_ended", &key(1), || panic!("asked twice")),
            Admission::Duplicate
        );
    }

    #[test]
    fn two_kinds_about_one_tentative_are_ruled_apart() {
        let mut ledger = DeliveryLedger::default();
        assert_eq!(
            ledger.accept("node_launched", &key(1), || false),
            Admission::Fresh
        );
        assert_eq!(
            ledger.accept("node_ended", &key(1), || false),
            Admission::Fresh
        );
    }

    #[test]
    fn an_end_ruled_but_not_recorded_stays_fresh_until_recorded() {
        let mut ledger = DeliveryLedger::default();
        assert_eq!(
            ledger.rule("node_ended", &key(1), || false),
            Admission::Fresh
        );
        // The completion was refused after the delivery: nothing recorded.
        assert_eq!(
            ledger.rule("node_ended", &key(1), || false),
            Admission::Fresh
        );
        ledger.record("node_ended", &key(1));
        assert_eq!(
            ledger.rule("node_ended", &key(1), || false),
            Admission::Duplicate
        );
    }

    #[test]
    fn a_forgotten_run_starts_over() {
        let mut ledger = DeliveryLedger::default();
        ledger.accept("node_ended", &key(2), || false);
        ledger.forget_run("r");
        assert_eq!(
            ledger.accept("node_ended", &key(1), || false),
            Admission::Fresh
        );
    }
}
