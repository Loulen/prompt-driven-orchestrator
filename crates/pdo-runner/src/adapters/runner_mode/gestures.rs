//! The gestures on one session, one at a time and in the order they arrived
//! (CORE-506): its launch, its resume, its kill, its stop and its reap never
//! run side by side. A reap the
//! daemon sends while the session launches waits for the launch, then stops
//! what it created: no session outlives it with a revoked token.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};

use super::RunnerSide;
use crate::domain::contract::{RunnerRequest, SessionOp};

/// The turns on one session: the next ticket handed out, the one served.
#[derive(Default)]
struct Turns {
    next: u64,
    serving: u64,
}

type Queue = Arc<(Mutex<Turns>, Condvar)>;
type Queues = Arc<Mutex<HashMap<String, Queue>>>;

/// One queue per session a gesture is on: its gestures run one at a time,
/// in the order their tickets were taken.
#[derive(Default)]
pub(crate) struct SessionGestures {
    queues: Queues,
}

/// A place in the queue of one session, taken when the gesture arrives.
pub(crate) struct Ticket {
    queues: Queues,
    session: String,
    queue: Queue,
    number: u64,
}

impl SessionGestures {
    /// A place for a gesture on `session`, after every one taken before.
    pub(crate) fn take(&self, session: &str) -> Ticket {
        let queue = self
            .queues
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(session.to_string())
            .or_default()
            .clone();
        let number = {
            let mut turns = queue.0.lock().unwrap_or_else(|e| e.into_inner());
            turns.next += 1;
            turns.next - 1
        };
        Ticket {
            queues: self.queues.clone(),
            session: session.to_string(),
            queue,
            number,
        }
    }

    /// Run `gesture` on `session` once every gesture on it before ran.
    pub(crate) fn one_at_a_time<T>(&self, session: &str, gesture: impl FnOnce() -> T) -> T {
        self.take(session).run(gesture)
    }

    #[cfg(test)]
    fn held(&self) -> usize {
        self.queues.lock().unwrap().len()
    }
}

impl Ticket {
    /// Wait for this ticket's turn, run `gesture`, then hand the turn on,
    /// even when the gesture panics.
    pub(crate) fn run<T>(self, gesture: impl FnOnce() -> T) -> T {
        let (lock, turn) = &*self.queue;
        let mut turns = lock.lock().unwrap_or_else(|e| e.into_inner());
        while turns.serving != self.number {
            turns = turn.wait(turns).unwrap_or_else(|e| e.into_inner());
        }
        drop(turns);
        gesture()
    }
}

impl Drop for Ticket {
    /// Its turn is over (run, or dropped unrun: it waits for its turn then
    /// gives it up): the next ticket's turn. A queue nobody waits on is gone.
    fn drop(&mut self) {
        let (lock, turn) = &*self.queue;
        let mut turns = lock.lock().unwrap_or_else(|e| e.into_inner());
        while turns.serving != self.number {
            turns = turn.wait(turns).unwrap_or_else(|e| e.into_inner());
        }
        turns.serving += 1;
        let idle = turns.serving == turns.next;
        drop(turns);
        turn.notify_all();
        if idle {
            let mut queues = self.queues.lock().unwrap_or_else(|e| e.into_inner());
            let still_idle = queues.get(&self.session).is_some_and(|queue| {
                let turns = queue.0.lock().unwrap_or_else(|e| e.into_inner());
                turns.serving == turns.next
            });
            if still_idle {
                queues.remove(&self.session);
            }
        }
    }
}

/// The session a request is a gesture on, one at a time with the others:
/// `None` for any other request (a read of its pane, a message).
pub(super) fn gesture_on(request: &RunnerRequest) -> Option<&str> {
    match request {
        RunnerRequest::LaunchNode(command) | RunnerRequest::LaunchInfra(command) => {
            Some(&command.session)
        }
        RunnerRequest::ResumeNode(command) => Some(&command.session),
        RunnerRequest::Session { session, op } => matches!(
            op,
            SessionOp::Kill | SessionOp::StopDeclared { .. } | SessionOp::ReapNode { .. }
        )
        .then_some(session.as_str()),
        _ => None,
    }
}

impl RunnerSide {
    /// A session of `run_id` was just created: when the daemon forgot the
    /// Run meanwhile, it is stopped at once, and the launch fails.
    pub(crate) fn not_forgotten(&self, run_id: &str, session: &str) -> anyhow::Result<()> {
        let forgotten = self
            .forgotten
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(run_id);
        if !forgotten {
            return Ok(());
        }
        self.untrack(session);
        self.tmux.kill(session);
        // Its launch may have made it again after the Run's was removed.
        if let Err(e) = self.embedded.drop_private_dir(run_id) {
            tracing::warn!("run {run_id}: {e:#}");
        }
        anyhow::bail!("run {run_id} was forgotten while {session} launched: stopped")
    }

    /// End the sessions launched here (`run_id`'s only, or all).
    pub(crate) fn end_sessions(&self, run_id: Option<&str>) {
        let ended: Vec<String> = {
            let mut sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
            let ended: Vec<String> = sessions
                .names()
                .filter(|s| {
                    run_id.is_none()
                        || crate::application::registry::run_of_session(s).as_deref() == run_id
                })
                .cloned()
                .collect();
            for s in &ended {
                sessions.remove(s);
            }
            ended
        };
        for session in &ended {
            self.untrack(session);
        }
        for session in ended {
            self.gestures
                .one_at_a_time(&session, || self.tmux.kill(&session));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    /// How many gestures ran at once at most, `threads` of them on the
    /// sessions `session_of` names.
    fn most_at_once(session_of: impl Fn(usize) -> String) -> usize {
        let gestures = Arc::new(SessionGestures::default());
        let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let threads: Vec<_> = (0..4)
            .map(|i| {
                let (gestures, now, most) = (gestures.clone(), now.clone(), most.clone());
                let session = session_of(i);
                std::thread::spawn(move || {
                    gestures.one_at_a_time(&session, || {
                        let running = now.fetch_add(1, Ordering::SeqCst) + 1;
                        most.fetch_max(running, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(50));
                        now.fetch_sub(1, Ordering::SeqCst);
                    })
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        assert_eq!(gestures.held(), 0, "no lock left behind");
        most.load(Ordering::SeqCst)
    }

    #[test]
    fn the_gestures_on_one_session_run_one_at_a_time() {
        assert_eq!(most_at_once(|_| "pdo-r-n-iter-1".into()), 1);
    }

    #[test]
    fn the_gestures_on_one_session_run_in_the_order_they_arrived() {
        let gestures = Arc::new(SessionGestures::default());
        let order = Arc::new(Mutex::new(Vec::new()));
        // The first holds its turn while the others arrive, in order.
        let first = gestures.take("s");
        let tickets: Vec<_> = (1..4)
            .map(|i| {
                let (gestures, order) = (gestures.clone(), order.clone());
                let (taken_tx, taken_rx) = std::sync::mpsc::channel();
                let thread = std::thread::spawn(move || {
                    let ticket = gestures.take("s");
                    taken_tx.send(()).unwrap();
                    // Later arrivals may reach the lock first.
                    std::thread::sleep(Duration::from_millis(20 * (4 - i)));
                    ticket.run(|| order.lock().unwrap().push(i));
                });
                taken_rx.recv().unwrap();
                thread
            })
            .collect();
        first.run(|| order.lock().unwrap().push(0));
        for thread in tickets {
            thread.join().unwrap();
        }
        assert_eq!(*order.lock().unwrap(), vec![0, 1, 2, 3]);
        assert_eq!(gestures.held(), 0, "no queue left behind");
    }

    #[test]
    fn the_gestures_on_different_sessions_run_side_by_side() {
        assert!(most_at_once(|i| format!("pdo-r-n{i}-iter-1")) > 1);
    }

    #[test]
    fn a_launch_a_kill_a_stop_and_a_reap_are_gestures_a_read_is_not() {
        let on = |op: SessionOp| {
            gesture_on(&RunnerRequest::Session {
                session: "s".into(),
                op,
            })
            .is_some()
        };
        assert!(on(SessionOp::Kill));
        assert!(on(SessionOp::StopDeclared { attempt: Some(1) }));
        assert!(on(SessionOp::ReapNode {
            run_id: "r".into(),
            node_id: "n".into(),
            iter: 1
        }));
        assert!(!on(SessionOp::Capture));
        assert!(!on(SessionOp::Alive));
    }
}
