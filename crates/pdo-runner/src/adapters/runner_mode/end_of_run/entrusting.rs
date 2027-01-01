//! The order of the lists of entrusted Runs, of the launches and of the tidies
//! (ADR-0136). A Run set aside then resumed elsewhere may come back here
//! within seconds, while the list that said it gone is still being applied:
//!
//! - a launch that reached the Runner before the tidy of its Run began spares
//!   the Run, whenever that list was read;
//! - one that reached it after waits for the end of the tidy
//!   ([`Entrusting::take`]).

use std::collections::{HashMap, HashSet};
use std::sync::{Condvar, Mutex, MutexGuard};

use crate::domain::contract::{RunnerRequest, SecretOp};
use crate::domain::end_of_run::{EntrustedRun, RunTidy};

/// The lists of entrusted Runs the Runner got, when each Run last launched
/// something against them, and the Runs being tidied.
#[derive(Default)]
pub(crate) struct Entrusting {
    book: Mutex<Book>,
    /// A Run is no longer in hand.
    released: Condvar,
    /// One list applied at a time.
    applying: Mutex<()>,
}

#[derive(Default)]
struct Book {
    /// How many lists arrived.
    lists: u64,
    /// For each Run, how many lists had arrived when its last launch did.
    touched: HashMap<String, u64>,
    /// The Runs held here that a list did not name: what stays of them is of
    /// a stay that is over, until it is tidied or something is launched in it.
    left: HashSet<String>,
    /// The Runs being tidied, or a launch looking at what stays of them.
    in_hand: HashSet<String>,
}

/// The Run `request` launches something of; `None` for any other request.
pub(super) fn launched_run(request: &RunnerRequest) -> Option<&str> {
    match request {
        RunnerRequest::PrepareRun(prepare) => Some(&prepare.run_id),
        RunnerRequest::LaunchNode(command) | RunnerRequest::LaunchInfra(command) => {
            Some(&command.key.run_id)
        }
        RunnerRequest::ResumeNode(command) => Some(&command.key.run_id),
        // Given to a Run that lives: a list written before never erases it.
        RunnerRequest::Secrets {
            run_id,
            op: SecretOp::Put { .. },
        } => Some(run_id),
        _ => None,
    }
}

impl Entrusting {
    /// A list arrived, naming `runs`, while the Runner holds `held`: its
    /// number.
    pub(super) fn arrived(&self, runs: &[EntrustedRun], held: Vec<String>) -> u64 {
        let named: HashSet<&str> = runs.iter().map(|run| run.run_id.as_str()).collect();
        let mut book = self.book();
        book.lists += 1;
        let gone = held.into_iter().filter(|run| !named.contains(run.as_str()));
        book.left.extend(gone);
        book.lists
    }

    /// `request` launches something of a Run: no list that arrived before
    /// it tidies that Run, unless its tidy began already.
    pub(in super::super) fn touch(&self, request: &RunnerRequest) {
        let Some(run_id) = launched_run(request) else {
            return;
        };
        let mut book = self.book();
        let lists = book.lists;
        book.touched.insert(run_id.to_string(), lists);
    }

    /// Whether list `list` leaves `run_id` alone: its launch came after.
    pub(super) fn spares(&self, run_id: &str, list: u64) -> bool {
        self.book().spares(run_id, list)
    }

    /// Whether no list arrived after `list`.
    pub(super) fn is_the_last(&self, list: u64) -> bool {
        self.book().lists == list
    }

    /// Held while a list is applied.
    pub(super) fn one_list_at_a_time(&self) -> MutexGuard<'_, ()> {
        self.applying.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// `run_id` in hand, once nothing else has it: until it is dropped, its
    /// tidy and its launches wait.
    pub(super) fn take(&self, run_id: &str) -> InHand<'_> {
        let mut book = self.when_released(run_id);
        self.in_hand(&mut book, run_id)
    }

    /// [`Self::take`], for the `tidy` list `list` asks of `run_id`; `None`
    /// when a launch of the Run came meanwhile.
    pub(super) fn take_for(&self, run_id: &str, list: u64, tidy: RunTidy) -> Option<InHand<'_>> {
        let mut book = self.when_released(run_id);
        if book.spares(run_id, list) {
            return None;
        }
        if tidy == RunTidy::Gone {
            book.forget(run_id);
        }
        Some(self.in_hand(&mut book, run_id))
    }

    /// Whether what stays of `run_id` was of a stay that is over: no longer
    /// said so.
    pub(super) fn no_longer_left(&self, run_id: &str) -> bool {
        self.book().left.remove(run_id)
    }

    /// Nothing is known of `run_id` any more.
    pub(super) fn forget(&self, run_id: &str) {
        self.book().forget(run_id);
    }

    fn when_released(&self, run_id: &str) -> MutexGuard<'_, Book> {
        self.released
            .wait_while(self.book(), |book| book.in_hand.contains(run_id))
            .unwrap_or_else(|e| e.into_inner())
    }

    fn in_hand(&self, book: &mut Book, run_id: &str) -> InHand<'_> {
        book.in_hand.insert(run_id.to_string());
        InHand {
            entrusting: self,
            run_id: run_id.to_string(),
        }
    }

    fn book(&self) -> MutexGuard<'_, Book> {
        self.book.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl Book {
    fn spares(&self, run_id: &str, list: u64) -> bool {
        self.touched.get(run_id).is_some_and(|&at| at >= list)
    }

    fn forget(&mut self, run_id: &str) {
        self.touched.remove(run_id);
        self.left.remove(run_id);
    }
}

/// A Run in hand ([`Entrusting::take`]), released when dropped.
pub(super) struct InHand<'a> {
    entrusting: &'a Entrusting,
    run_id: String,
}

impl Drop for InHand<'_> {
    fn drop(&mut self) {
        self.entrusting.book().in_hand.remove(&self.run_id);
        self.entrusting.released.notify_all();
    }
}
