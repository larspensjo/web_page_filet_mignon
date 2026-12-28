mod checkpoint;
mod runtime_state;
mod store_files;

use std::sync::Arc;

pub use checkpoint::{
    load_briefing_checkpoint, load_checkpoint_record, save_briefing_checkpoint, CheckpointRead,
};
pub(crate) use checkpoint::{save_checkpoint_sequenced, save_portfolio_record};
#[cfg(test)]
pub(crate) use runtime_state::loaded;
#[cfg(test)]
use runtime_state::pending_legacy_session;
#[cfg(test)]
pub(crate) use runtime_state::startup_result;
pub use runtime_state::{
    load_runtime_state, read_runtime_state, RuntimeSession, RuntimeStartup, RuntimeStateRead,
    RuntimeStateRecoveryFailed, RuntimeStateWriter, RuntimeUnavailable, RuntimeWriteNotice,
};
pub(crate) use store_files::{
    blank_ron_contains_nul, prepare_synced_ron, read_startup_bytes, retain_unreadable_file,
};

pub struct StartupPersistence {
    pub runtime: RuntimeStartup,
    pub blacklist: crate::BlacklistStartup,
}

#[derive(Clone)]
pub struct PersistenceWriters {
    pub runtime: Option<Arc<RuntimeStateWriter>>,
    pub blacklist: Option<Arc<crate::BlacklistWriter>>,
}

impl StartupPersistence {
    pub fn writers(&self) -> PersistenceWriters {
        PersistenceWriters {
            runtime: self
                .runtime
                .as_ref()
                .ok()
                .map(|session| session.writer.clone()),
            blacklist: self
                .blacklist
                .as_ref()
                .ok()
                .and_then(crate::BlacklistRead::writer),
        }
    }
}
