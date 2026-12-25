//! The locks that order what is written to the log: the admission of the
//! sessions, the end of a Run against its launches, and against its pause.
//!
//! None is reentrant. The admission lock is always taken first.

use std::sync::Arc;

use tokio::sync::{Mutex, MutexGuard};

use crate::Runs;

/// What [`Runs::hold_end`] holds until the end is in the log.
pub(crate) struct EndHeld<'a> {
    _launches: MutexGuard<'a, ()>,
    _pauses: MutexGuard<'a, ()>,
}

impl Runs {
    /// Serializes admission (see the field): the create path holds it too.
    pub fn admission_lock(&self) -> &Mutex<()> {
        &self.admission_lock
    }

    /// The admission lock, owned: what a Session hébergée holds from its
    /// count until it is recorded (ADR-0092).
    pub fn admission_lock_owned(&self) -> Arc<Mutex<()>> {
        self.admission_lock.clone()
    }

    /// Held from the last read of a Run to the write of its end: meanwhile no
    /// node is launched and no pause is written (CORE-678).
    pub(crate) async fn hold_end(&self) -> EndHeld<'_> {
        EndHeld {
            _launches: self.admission_lock.lock().await,
            _pauses: self.pause_lock.lock().await,
        }
    }

    /// Held from the read of a Run to the write of its pause: meanwhile its end
    /// is not written. Not the admission lock: a pause must refuse the launches
    /// queued behind it, not wait for them.
    pub(crate) async fn hold_pause(&self) -> MutexGuard<'_, ()> {
        self.pause_lock.lock().await
    }
}
