//! Ctrl+C (and SIGTERM) asked of a command that has something to undo first:
//! noted, for the command to read, then the end the signal would have given.

use std::sync::atomic::{AtomicI32, Ordering};

/// The first signal received, `0` before any.
static ASKED: AtomicI32 = AtomicI32::new(0);

/// The process listening to SIGINT and SIGTERM, to the end of the command.
pub(super) struct Interrupt(());

impl Interrupt {
    /// Note SIGINT and SIGTERM from now on. One ignored already stays so (a
    /// command in the background of a script).
    pub(super) fn listen() -> Self {
        let note = note as extern "C" fn(libc::c_int);
        for signal in [libc::SIGINT, libc::SIGTERM] {
            // SAFETY: the handler makes only async-signal-safe calls.
            let before = unsafe { libc::signal(signal, note as libc::sighandler_t) };
            if before == libc::SIG_IGN {
                // SAFETY: as it was.
                unsafe { libc::signal(signal, before) };
            }
        }
        Self(())
    }

    /// Whether the command was asked to stop.
    pub(super) fn asked(&self) -> bool {
        ASKED.load(Ordering::SeqCst) != 0
    }

    /// End as the signal noted does by default: the shell sees a command
    /// interrupted (`130` for Ctrl+C), and the loop of a script stops.
    pub(super) fn end_as_interrupted(&self) -> ! {
        let signal = ASKED.load(Ordering::SeqCst);
        // SAFETY: plain system calls.
        unsafe {
            libc::signal(signal, libc::SIG_DFL);
            libc::raise(signal);
        }
        // The signal is blocked: the code a shell would have given.
        std::process::exit(128 + signal)
    }
}

/// Note the first signal. A second Ctrl+C ends the command at once; a second
/// SIGTERM does not: `timeout` sends it to the command, then to its group.
extern "C" fn note(signal: libc::c_int) {
    let first = ASKED
        .compare_exchange(0, signal, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok();
    if !first && signal == libc::SIGINT {
        // SAFETY: both are async-signal-safe. The signal raised is held until
        // this handler returns, and takes the default action then.
        unsafe {
            libc::signal(signal, libc::SIG_DFL);
            libc::raise(signal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sigterm_sent_twice_is_noted_and_ends_nothing() {
        let interrupt = Interrupt::listen();
        for _ in 0..2 {
            // SAFETY: a plain system call, to this thread.
            unsafe { libc::raise(libc::SIGTERM) };
            assert!(interrupt.asked());
        }
    }
}
