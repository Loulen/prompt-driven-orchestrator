//! The decision side's end of the link with a Runner: it opens it with the
//! handshake, rules on every reliable event (applied once per Tentative, the
//! end of a superseded Tentative ignored) and acknowledges it.

use std::sync::{Arc, Mutex};

use tracing::{info, warn};

use super::Runner;
use crate::domain::contract::{AttemptKey, DeliveryClass, Hello, ProtocolMismatch, Sequenced};
use crate::domain::guarantees::{Admission, DeliveryLedger};

/// An open link: the Runner, the version both sides speak, the ledger.
pub struct RunnerLink {
    runner: Arc<dyn Runner>,
    protocol: u32,
    runner_name: String,
    ledger: Mutex<DeliveryLedger>,
}

impl RunnerLink {
    /// Open the link with `runner`: the handshake, then every reliable event
    /// the Runner still holds is sent again.
    pub fn open(runner: Arc<dyn Runner>) -> Result<Self, ProtocolMismatch> {
        let hello = Hello::current();
        let welcome = runner.hello(&hello)?;
        if !hello.protocols.contains(&welcome.protocol) {
            return Err(ProtocolMismatch {
                offered: hello.protocols,
                spoken: vec![welcome.protocol],
            });
        }
        info!(
            "runner link open: `{}` speaks protocol {}",
            welcome.runner, welcome.protocol
        );
        let link = Self {
            runner,
            protocol: welcome.protocol,
            runner_name: welcome.runner,
            ledger: Mutex::new(DeliveryLedger::default()),
        };
        link.runner.resend_unacknowledged();
        Ok(link)
    }

    /// The Runner behind the link.
    pub fn runner(&self) -> &Arc<dyn Runner> {
        &self.runner
    }

    /// The protocol version both sides speak.
    pub fn protocol(&self) -> u32 {
        self.protocol
    }

    /// How the Runner names itself.
    pub fn runner_name(&self) -> &str {
        &self.runner_name
    }

    /// Note that the decision side launched `key`: an end of an older attempt
    /// of the same iteration is stale from now on.
    pub fn launched(&self, key: &AttemptKey) {
        self.ledger().launched(key);
    }

    /// Rule on one event. A best-effort event is always fresh and never
    /// acknowledged; a reliable one is ruled by the ledger, `already_applied`
    /// answering from the durable event log for a Tentative the ledger does
    /// not know (after a restart).
    pub fn admit(&self, event: &Sequenced, already_applied: impl FnOnce() -> bool) -> Admission {
        if event.event.class() == DeliveryClass::BestEffort {
            return Admission::Fresh;
        }
        let Some(key) = event.event.key() else {
            return Admission::Fresh;
        };
        let admission = self
            .ledger()
            .accept(event.event.kind(), key, already_applied);
        if admission == Admission::Stale {
            warn!(
                "runner `{}`: {} for {key} arrived after a newer attempt started — ignored",
                self.runner_name,
                event.event.kind()
            );
        }
        admission
    }

    /// The decision side applied (or ruled out) event `seq`: the Runner never
    /// sends it again.
    pub fn ack(&self, event: &Sequenced) {
        if event.event.class() == DeliveryClass::Reliable {
            self.runner.ack_event(event);
        }
    }

    /// Rule on a reliable reply without recording it (the Fin de nœud a
    /// delivery answers with): [`Self::settled`] records it once its effect is
    /// durable, so a copy arriving before that is applied again.
    pub fn rule(&self, event: &Sequenced, already_applied: impl FnOnce() -> bool) -> Admission {
        match event.event.key() {
            Some(key) if event.event.class() == DeliveryClass::Reliable => {
                self.ledger().rule(event.event.kind(), key, already_applied)
            }
            _ => Admission::Fresh,
        }
    }

    /// `event`'s effect is durable: record it, then acknowledge it.
    pub fn settled(&self, event: &Sequenced) {
        if let Some(key) = event.event.key() {
            self.ledger().record(event.event.kind(), key);
        }
        self.ack(event);
    }

    /// Forget a Run on both sides.
    pub fn forget_run(&self, run_id: &str) {
        self.ledger().forget_run(run_id);
        self.runner.forget_run(run_id);
    }

    fn ledger(&self) -> std::sync::MutexGuard<'_, DeliveryLedger> {
        self.ledger.lock().unwrap_or_else(|e| e.into_inner())
    }
}
