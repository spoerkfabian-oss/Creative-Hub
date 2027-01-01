//! Background jobs in the recordings of Timesaver, so that a recording of a crash shows what the
//! hub was doing. The steps themselves are marked with `zone!` in [`crate::job`].

use std::sync::OnceLock;

use trace_client::Handle;

/// The recording of this hub, if it is measured.
static RECORDING: OnceLock<Handle> = OnceLock::new();

/// Lets the jobs that start from now on record into `handle`.
pub fn record_into(handle: Handle) {
    // Called once, by `main`.
    let _ = RECORDING.set(handle);
}

/// Shows the current thread as a row with this name, until it ends. Without a recording nothing
/// happens. Only for threads of jobs: each takes 2 MiB while it runs.
pub fn show_thread(name: &str) {
    if let Some(handle) = RECORDING.get() {
        handle.register_thread(name);
    }
}
