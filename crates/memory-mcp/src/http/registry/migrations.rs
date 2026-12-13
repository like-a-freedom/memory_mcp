//! Control-namespace migration catalog.
//!
//! The durable runner lives on `SurrealRegistryStore` so it can use the same
//! bound SurrealDB connection as the registry. This module owns only the
//! append-only catalog.

use crate::storage::migrations::MigrationScript;

// Deployment must not depend on the build host's source checkout.
macro_rules! registry_catalog {
    ($($name:literal),+ $(,)?) => {
        pub(super) const REGISTRY_MIGRATIONS: &[MigrationScript] = &[
            $(MigrationScript {
                file_name: concat!($name, ".surql"),
                sql: include_str!(concat!("../../../migrations/", $name, ".surql")),
            }),+
        ];
    };
}

registry_catalog!(
    "001_registry",
    "045_deletion_and_usage_hardening",
    "046_registry_correctness",
    "047_local_admin_auth",
    "048_browser_auth_policy_methods",
    "049_identity_change_audit",
    "050_browser_auth_method_removal",
    "051_local_admin_table_permissions",
    "052_account_display_name",
    "060_api_key_grants",
    "061_oidc_auth_time_upgrade",
    "062_api_key_authority",
    "063_api_key_withdrawal_policy",
);
