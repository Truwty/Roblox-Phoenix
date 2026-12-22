#![forbid(unsafe_code)]

pub mod journal;
pub use journal::{
    DirectoryInstall, RecoveryReport, TransactionError, TransactionFile,
    install_directory_transactionally, recover_incomplete_transactions,
};

//! Rollback primitives for Phenoix-owned staging. This API must never target Roblox directories.

use std::mem::DropGuard;

type UndoFn = Box<dyn FnOnce() + Send + 'static>;

#[derive(Default)]
pub struct UndoJournal {
    actions: Vec<UndoFn>,
}

impl UndoJournal {
    pub fn register(&mut self, undo: impl FnOnce() + Send + 'static) {
        self.actions.push(Box::new(undo));
    }

    fn rollback(&mut self) {
        while let Some(action) = self.actions.pop() {
            action();
        }
    }
}

/// Runs preparation with automatic reverse-order rollback on every returned error.
/// With panic=abort, crash recovery is provided by the durable transaction journal described
/// in ARCHITECTURE.md; destructors cannot run after process termination.
pub fn run_transaction<T, E>(
    prepare: impl FnOnce(&mut UndoJournal) -> Result<T, E>,
) -> Result<T, E> {
    let mut guard = DropGuard::new(UndoJournal::default(), |mut journal| journal.rollback());
    match prepare(&mut guard) {
        Ok(value) => {
            let _committed_journal = DropGuard::dismiss(guard);
            Ok(value)
        }
        Err(error) => Err(error),
    }
}
