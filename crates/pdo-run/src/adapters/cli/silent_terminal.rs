//! The terminal without echo, for what `pdo secret set` reads. It is given
//! back as it was on every way out, a signal included: a shell such as `sh`
//! does not turn the echo on again by itself.

use std::os::fd::BorrowedFd;
use std::sync::OnceLock;

use anyhow::{Context, Result};
use rustix::termios::{tcgetattr, tcsetattr, LocalModes, OptionalActions, Termios};

/// The signals that end the command at its prompt, Ctrl-C first.
const ENDING: [libc::c_int; 4] = [libc::SIGINT, libc::SIGQUIT, libc::SIGTERM, libc::SIGHUP];

/// The modes to give back, where a signal's handler can read them.
static SHOWN: OnceLock<Termios> = OnceLock::new();

/// The standard input without echo, until dropped.
pub(super) struct Silent {
    shown: Termios,
    /// The signals taken over, and what each did before.
    signals: Vec<(libc::c_int, libc::sighandler_t)>,
}

impl Silent {
    pub(super) fn stdin() -> Result<Self> {
        let shown = tcgetattr(terminal()).context("cannot read the terminal's modes")?;
        let _ = SHOWN.set(shown.clone());
        let mut silent = shown.clone();
        silent.local_modes.remove(LocalModes::ECHO);
        // The newline alone, so that what follows starts its own line.
        silent.local_modes.insert(LocalModes::ECHONL);

        // The signals first: none comes between the two and leaves it silent.
        let mut guard = Self {
            shown,
            signals: Vec::new(),
        };
        let give_back = give_back_and_end as extern "C" fn(libc::c_int);
        for signal in ENDING {
            guard.take_over(signal, give_back as libc::sighandler_t);
        }
        // Ctrl-Z would hand the shell a silent terminal: it does nothing here.
        guard.take_over(libc::SIGTSTP, libc::SIG_IGN);

        tcsetattr(terminal(), OptionalActions::Flush, &silent)
            .context("cannot turn the terminal's echo off")?;
        Ok(guard)
    }

    /// `signal` does `action` from now on; one ignored already stays so.
    fn take_over(&mut self, signal: libc::c_int, action: libc::sighandler_t) {
        // SAFETY: `action` is SIG_IGN or a handler that makes only
        // async-signal-safe calls.
        let before = unsafe { libc::signal(signal, action) };
        if before == libc::SIG_ERR {
            return;
        }
        if before == libc::SIG_IGN {
            // SAFETY: as it was.
            unsafe { libc::signal(signal, before) };
            return;
        }
        self.signals.push((signal, before));
    }
}

impl Drop for Silent {
    fn drop(&mut self) {
        let _ = tcsetattr(terminal(), OptionalActions::Flush, &self.shown);
        for (signal, before) in &self.signals {
            // SAFETY: what `signal` answered when it was taken over.
            unsafe { libc::signal(*signal, *before) };
        }
    }
}

fn terminal() -> BorrowedFd<'static> {
    // SAFETY: nothing in this process closes its standard input.
    unsafe { BorrowedFd::borrow_raw(libc::STDIN_FILENO) }
}

/// Give the terminal back, what was typed dropped, then end as `signal` does
/// by default: the shell sees a command interrupted.
extern "C" fn give_back_and_end(signal: libc::c_int) {
    // Async-signal-safe calls only: an atomic read, then system calls.
    if let Some(shown) = SHOWN.get() {
        let _ = tcsetattr(terminal(), OptionalActions::Flush, shown);
    }
    // SAFETY: both are async-signal-safe. The signal raised is held until
    // this handler returns, and takes the default action then.
    unsafe {
        libc::signal(signal, libc::SIG_DFL);
        libc::raise(signal);
    }
}
