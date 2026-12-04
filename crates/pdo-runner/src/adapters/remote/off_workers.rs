//! A wait for a reply on the calling thread that never holds a worker of
//! the daemon's runtime.

/// Run `wait` (a send, then a wait for the reply on this thread) without
/// holding a worker of a multi-thread tokio runtime: a link whose
/// [`FrameLink::send`] wakes a task of that runtime (its writer) would
/// otherwise leave the task queued behind the very worker that waits for its
/// reply, until the timeout. Every caller should already be off the workers
/// (`spawn_blocking`); this is the net for one that is not. Elsewhere (a
/// thread of its own, a blocking thread) it simply runs `wait`.
pub(super) fn off_the_workers<T>(wait: impl FnOnce() -> T) -> T {
    let multi_thread = tokio::runtime::Handle::try_current()
        .is_ok_and(|h| h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread);
    if multi_thread {
        tokio::task::block_in_place(wait)
    } else {
        wait()
    }
}
