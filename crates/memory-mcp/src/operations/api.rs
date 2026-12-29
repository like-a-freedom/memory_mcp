//! Operator workflows available at the composition boundary.
#[cfg(feature = "control-plane")]
mod control;
#[cfg(feature = "control-plane")]
pub use control::*;

/// Re-embedding can run only while the tenant is eligible for dispatch.
#[cfg(feature = "control-plane")]
pub fn ensure_reembed_eligible(
    status: crate::models::registry::TenantStatus,
) -> Result<(), crate::error::MemoryError> {
    if status != crate::models::registry::TenantStatus::Ready {
        return Err(crate::error::MemoryError::Conflict(
            "tenant is not ready for re-embedding".into(),
        ));
    }
    Ok(())
}

pub(crate) use super::agent_upgrade::{
    UpgradeMode, inspect, prepare_primary, upgrade_copy, verify,
};

#[cfg(feature = "streamable-http")]
pub(crate) use super::agent_upgrade::{
    copy_offline_store, create_upgrade_directory, existing_store, open_offline_copy, open_report,
    ready, save_report, track_extensions, verify_preserved, workspace,
};
