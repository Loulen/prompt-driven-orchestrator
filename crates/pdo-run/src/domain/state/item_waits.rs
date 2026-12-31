//! What each item of a collection waits for, and which one its node speaks for
//! while some of them wait for the user (CORE-676): the first that asked.

use std::cmp::Reverse;

use super::{AwaitingInfo, IterationInfo, NodeState, NodeStatus};
use crate::domain::declared_wait::opens_declared_wait;

impl NodeState {
    /// What lap `iter` waits for: its own wait when it is an item of a
    /// collection, else the node's when it speaks for that lap. `None` for a lap
    /// that waits for nobody.
    pub fn lap_awaiting(&self, iter: i64) -> Option<&AwaitingInfo> {
        let row = self.iterations.iter().find(|row| row.iter == iter);
        row.and_then(own_wait).or_else(|| {
            let speaks = self.iter == iter && self.status == NodeStatus::AwaitingUser;
            speaks.then_some(self.awaiting.as_ref()).flatten()
        })
    }

    /// The laps that wait for an answer, by lap.
    pub fn awaiting_laps(&self) -> Vec<i64> {
        let mut laps: Vec<i64> = self.iterations.iter().map(|row| row.iter).collect();
        laps.push(self.iter);
        laps.sort_unstable();
        laps.dedup();
        laps.retain(|iter| self.lap_awaiting(*iter).is_some());
        laps
    }

    /// Item `iter` waits for `wait`, on its own row.
    pub fn item_asks(&mut self, iter: i64, wait: &AwaitingInfo) {
        if let Some(row) = self.iterations.iter_mut().find(|row| row.iter == iter) {
            row.awaiting = Some(wait.clone());
        }
    }

    /// What a member of an open collection reads, its rows sorted. While items
    /// wait for the user, it waits at the first that asked, whatever the others
    /// do; a failure alone hides a question. It is completed once all its items
    /// ended: until then it reads `running`, at an item at work.
    pub fn speak_for_items_at_work(&mut self) {
        use NodeStatus::{AwaitingUser, Completed, Failed, Running, Skipped, Stale};
        if matches!(self.status, Failed | Stale) {
            return;
        }
        if let Some((iter, wait)) = self.first_question() {
            self.awaiting = Some(wait);
            self.speaks_for(iter, AwaitingUser);
            return;
        }
        if !matches!(self.status, AwaitingUser | Running | Completed | Skipped) {
            return;
        }
        if let Some(lap) = self.laps_at_work().last() {
            self.speaks_for(lap.iter, Running);
        } else if self.status == AwaitingUser {
            // The item that asked ended behind a later one.
            let last = self.iterations.last();
            if let Some((iter, status)) = last.map(|row| (row.iter, row.status.clone())) {
                (self.iter, self.status) = (iter, status);
            }
        }
    }

    fn speaks_for(&mut self, iter: i64, status: NodeStatus) {
        (self.iter, self.status) = (iter, status);
        let mut rows = self.iterations.iter();
        if let Some(row) = rows.find(|row| row.iter == iter) {
            self.started_at = row.started_at.clone();
        }
        self.completed_at = None;
        self.failure_reason = None;
        self.skip_reason = None;
    }

    /// The first item that asked, and its wait as the node says it: its rank and
    /// how many others wait. An item parked on its child runs waits for nobody:
    /// it comes after every question.
    fn first_question(&self) -> Option<(i64, AwaitingInfo)> {
        let waits = || {
            let rows = self.iterations.iter();
            rows.filter_map(|row| Some((row, own_wait(row)?)))
        };
        let (first, wait) = waits().min_by_key(|(row, wait)| {
            // A question asked again keeps the time of the first one.
            let since = row.open_wait_since.as_ref().unwrap_or(&wait.since);
            (Reverse(opens_declared_wait(&wait.cause)), since, row.iter)
        })?;
        let asks = opens_declared_wait(&wait.cause);
        let alike = waits().filter(|(_, other)| opens_declared_wait(&other.cause) == asks);
        let others = alike.count() as i64 - 1;
        let told = AwaitingInfo {
            item: Some(first.iter),
            others_waiting: (others > 0).then_some(others),
            ..wait.clone()
        };
        Some((first.iter, told))
    }
}

fn own_wait(row: &IterationInfo) -> Option<&AwaitingInfo> {
    let waits = row.status == NodeStatus::AwaitingUser;
    waits.then_some(row.awaiting.as_ref()).flatten()
}

#[cfg(test)]
#[path = "item_waits_tests.rs"]
mod tests;
