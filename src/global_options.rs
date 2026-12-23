//! The lock over Binaryen's global options.
//!
//! Binaryen keeps its optimisation options (the optimisation and shrink levels, whether to write
//! debug info, and the rest of the `BinaryenSet*` options) in process-wide variables with no
//! synchronisation, which optimising and writing a module read. Every call of the wrapper that
//! sets or reads them holds this lock, so modules built on several threads at once never race on
//! them. The options the wrapper doesn't set keep Binaryen's defaults, unless other code of the
//! process sets them through the raw bindings, which it may do only while this crate reads none.

use std::sync::{Mutex, MutexGuard, PoisonError};

static GLOBAL_OPTIONS: Mutex<()> = Mutex::new(());

/// Takes the lock over Binaryen's global options, held until the guard is dropped.
pub(crate) fn lock() -> MutexGuard<'static, ()> {
    // The lock guards no data of its own, so a thread that panicked while holding it left
    // nothing half-changed on the Rust side.
    GLOBAL_OPTIONS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}
