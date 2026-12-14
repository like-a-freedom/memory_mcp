//! Read-only inventory of the HTTP profile's configured storage targets.
//!
//! Embedded stores are exclusive filesystem resources. Resolve both targets
//! before connecting either one so aliases and nested directories cannot cause
//! partial startup side effects.

use std::path::{Path, PathBuf};

use crate::config::SurrealTargetConfig;
use crate::error::MemoryError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HttpStorageInventory {
    pub(crate) share_control_engine_with_tenants: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum StorageTarget {
    Embedded(PathBuf),
    Memory,
    Remote,
}

pub(crate) fn preflight(
    control: &SurrealTargetConfig,
    tenant: &SurrealTargetConfig,
) -> Result<HttpStorageInventory, MemoryError> {
    validate_binding(control)?;
    validate_binding(tenant)?;

    let control_target = classify_target(control)?;
    let tenant_target = classify_target(tenant)?;

    let share_control_engine_with_tenants = match (&control_target, &tenant_target) {
        (StorageTarget::Embedded(control_path), StorageTarget::Embedded(tenant_path)) => {
            if control_path == tenant_path {
                if !same_credentials(control, tenant) {
                    return Err(MemoryError::ConfigInvalid(
                        "control and tenant targets use the same SurrealKV path with different credentials".into(),
                    ));
                }
                true
            } else {
                if control_path.starts_with(tenant_path) || tenant_path.starts_with(control_path) {
                    return Err(MemoryError::ConfigInvalid(
                        "control and tenant SurrealKV paths must not overlap".into(),
                    ));
                }
                false
            }
        }
        (StorageTarget::Memory, StorageTarget::Memory)
        | (StorageTarget::Remote, StorageTarget::Remote) => {
            control.url.trim() == tenant.url.trim() && same_credentials(control, tenant)
        }
        _ => false,
    };

    let same_binding = control.namespace.trim() == tenant.namespace.trim()
        && control.database.trim() == tenant.database.trim();
    let same_target = match (&control_target, &tenant_target) {
        (StorageTarget::Embedded(control_path), StorageTarget::Embedded(tenant_path)) => {
            control_path == tenant_path
        }
        (StorageTarget::Memory, StorageTarget::Memory) => {
            control.url.trim() == tenant.url.trim() && same_credentials(control, tenant)
        }
        (StorageTarget::Remote, StorageTarget::Remote) => control.url.trim() == tenant.url.trim(),
        _ => false,
    };
    if same_binding && same_target {
        return Err(MemoryError::ConfigInvalid(
            "control and tenant storage must use different namespace/database bindings".into(),
        ));
    }

    Ok(HttpStorageInventory {
        share_control_engine_with_tenants,
    })
}

fn validate_binding(target: &SurrealTargetConfig) -> Result<(), MemoryError> {
    if !super::registry::storage::is_safe_identifier(target.namespace.trim()) {
        return Err(MemoryError::Validation(
            "registry namespace is not a safe identifier".into(),
        ));
    }
    if !super::registry::storage::is_safe_identifier(target.database.trim()) {
        return Err(MemoryError::Validation(
            "registry database is not a safe identifier".into(),
        ));
    }
    Ok(())
}

fn classify_target(target: &SurrealTargetConfig) -> Result<StorageTarget, MemoryError> {
    let url = target.url.trim();
    if url == "mem" || url == "mem://" {
        return Ok(StorageTarget::Memory);
    }

    if let Some(path) = url
        .strip_prefix("surrealkv://")
        .or_else(|| url.strip_prefix("rocksdb://"))
    {
        if path.trim().is_empty() {
            return Err(MemoryError::ConfigInvalid(
                "SurrealKV storage path must not be empty".into(),
            ));
        }
        return canonical_store_path(Path::new(path)).map(StorageTarget::Embedded);
    }

    if ["ws://", "wss://"]
        .iter()
        .any(|scheme| url.starts_with(scheme) && !url[scheme.len()..].trim().is_empty())
    {
        if target.username.trim().is_empty() || target.password.trim().is_empty() {
            return Err(MemoryError::ConfigInvalid(
                "remote SurrealDB credentials must not be empty".into(),
            ));
        }
        return Ok(StorageTarget::Remote);
    }

    Err(MemoryError::ConfigInvalid(
        "unsupported SurrealDB storage URL scheme".into(),
    ))
}

fn same_credentials(left: &SurrealTargetConfig, right: &SurrealTargetConfig) -> bool {
    left.username == right.username && left.password == right.password
}

fn canonical_store_path(path: &Path) -> Result<PathBuf, MemoryError> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|error| {
                MemoryError::ConfigInvalid(format!(
                    "could not resolve the current directory for SurrealKV storage: {error}"
                ))
            })?
            .join(path)
    };
    let mut ancestor = absolute;
    let mut missing_components = Vec::new();
    loop {
        match std::fs::symlink_metadata(&ancestor) {
            Ok(_) => break,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let Some(name) = ancestor.file_name() else {
                    return Err(MemoryError::ConfigInvalid(
                        "SurrealKV storage path has no existing ancestor".into(),
                    ));
                };
                missing_components.push(name.to_os_string());
                if !ancestor.pop() {
                    return Err(MemoryError::ConfigInvalid(
                        "SurrealKV storage path has no existing ancestor".into(),
                    ));
                }
            }
            Err(error) => {
                return Err(MemoryError::ConfigInvalid(format!(
                    "could not inspect SurrealKV storage path: {error}"
                )));
            }
        }
    }

    let mut canonical = std::fs::canonicalize(&ancestor).map_err(|error| {
        MemoryError::ConfigInvalid(format!(
            "could not resolve an existing ancestor of the SurrealKV storage path: {error}"
        ))
    })?;
    let ancestor_metadata = std::fs::metadata(&canonical).map_err(|error| {
        MemoryError::ConfigInvalid(format!(
            "could not inspect an existing ancestor of the SurrealKV storage path: {error}"
        ))
    })?;
    if !ancestor_metadata.is_dir() {
        return Err(MemoryError::ConfigInvalid(
            "SurrealKV storage path must be inside a directory".into(),
        ));
    }
    for component in missing_components.iter().rev() {
        canonical.push(component);
    }

    Ok(canonical)
}

pub(crate) fn preflight_existing(
    control: &SurrealTargetConfig,
    tenant: &SurrealTargetConfig,
) -> Result<HttpStorageInventory, MemoryError> {
    for target in [control, tenant] {
        match classify_target(target)? {
            StorageTarget::Embedded(path) => {
                if crate::config::experimental_upgrade_from_3x() {
                    return Err(MemoryError::ConfigInvalid(
                        "offline inspection forbids automatic engine upgrades".into(),
                    ));
                }
                crate::operations::api::existing_store(&path)?;
            }
            StorageTarget::Remote => {}
            StorageTarget::Memory => {
                return Err(MemoryError::ConfigInvalid(
                    "offline inspection requires durable storage".into(),
                ));
            }
        }
    }
    preflight(control, tenant)
}

pub(crate) struct CheckedInventory {
    pub report: serde_json::Value,
    pub bindings: Vec<super::registry::models::NamespaceBinding>,
}

pub(crate) struct OfflineCopies {
    pub control_url: String,
    pub tenant_url: String,
    pub source: [u8; 32],
    pub shared: bool,
    _locks: Vec<std::fs::File>,
}

pub(crate) fn copy_http_store(
    control: &SurrealTargetConfig,
    tenant: &SurrealTargetConfig,
    destination: &Path,
    resume: bool,
) -> Result<OfflineCopies, MemoryError> {
    use crate::operations::api::{copy_offline_store, open_offline_copy};
    use sha2::{Digest, Sha256};
    let inventory = preflight_existing(control, tenant)?;
    let (StorageTarget::Embedded(registry), StorageTarget::Embedded(data)) =
        (classify_target(control)?, classify_target(tenant)?)
    else {
        return Err(MemoryError::ConfigInvalid(
            "HTTP filesystem copy requires embedded stores".into(),
        ));
    };
    let prepare = if resume {
        open_offline_copy
    } else {
        copy_offline_store
    };
    if inventory.share_control_engine_with_tenants {
        let (path, source, lock) = prepare(&registry, destination)?;
        let url = format!("surrealkv://{path}");
        return Ok(OfflineCopies {
            control_url: url.clone(),
            tenant_url: url,
            shared: true,
            source,
            _locks: vec![lock],
        });
    }
    let invalid =
        || MemoryError::ConfigInvalid("choose an isolated destination for both HTTP stores".into());
    let root = canonical_store_path(destination)?;
    if [&registry, &data]
        .iter()
        .any(|path| root.starts_with(path) || path.starts_with(&root))
    {
        return Err(invalid());
    }
    if !resume {
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&root).map_err(|_| invalid())?;
    }
    let registry_copy = root.join("control");
    let tenant_copy = root.join("tenants");
    if resume
        && (registry_copy.canonicalize().map_err(|_| invalid())? != registry_copy
            || tenant_copy.canonicalize().map_err(|_| invalid())? != tenant_copy)
    {
        return Err(invalid());
    }
    let (control_path, control_digest, control_lock) = prepare(&registry, &registry_copy)?;
    let (tenant_path, tenant_digest, tenant_lock) = prepare(&data, &tenant_copy)?;
    let source = Sha256::new()
        .chain_update(b"http-split-v1")
        .chain_update(control_digest)
        .chain_update(tenant_digest)
        .finalize()
        .into();
    Ok(OfflineCopies {
        control_url: format!("surrealkv://{control_path}"),
        tenant_url: format!("surrealkv://{tenant_path}"),
        shared: false,
        source,
        _locks: vec![control_lock, tenant_lock],
    })
}

async fn require_empty_extras(
    engine: &super::registry::PrivilegedEngine,
    mut actual: std::collections::BTreeSet<String>,
    allowed: &[(&str, &str)],
) -> Result<(), MemoryError> {
    // Standalone v4 creates main/main. Startup can also create the
    // configured probe binding. Neither may hide any application tables.
    for &(ns, db) in allowed {
        if actual.remove(ns) {
            engine.require_database(ns, db).await?;
            let default = engine.bind_namespace(ns, db).await?;
            if default.inventory().await?.tables().next().is_some() {
                return Err(MemoryError::Unavailable(
                    "unexpected tables in unregistered database".into(),
                ));
            }
        }
    }
    if !actual.is_empty() {
        return Err(MemoryError::Unavailable(
            "unregistered tenant namespace".into(),
        ));
    }
    Ok(())
}

pub(crate) async fn inspect_bindings(
    store: &super::registry::SurrealRegistryStore,
    engine: &super::registry::PrivilegedEngine,
    target: &SurrealTargetConfig,
    shared: bool,
    resuming: bool,
) -> Result<CheckedInventory, MemoryError> {
    use super::registry::models::TenantStatus;
    use crate::storage::migrations;
    use serde_json::json;
    use sha2::{Digest, Sha256};
    use std::collections::BTreeSet;

    let grants = store.offline_grant_manifest(resuming).await?;
    let control = store
        .privileged_engine()
        .bind_namespace(store.namespace(), store.database())
        .await?;
    let mut actual: BTreeSet<_> = engine.list_namespaces().await?.into_iter().collect();
    if shared {
        actual.remove(store.namespace());
    } else {
        let registry = store.privileged_engine();
        let mut extras: BTreeSet<_> = registry.list_namespaces().await?.into_iter().collect();
        extras.remove(store.namespace());
        require_empty_extras(&registry, extras, &[("main", "main")]).await?;
    }
    let mut cursor = None;
    let mut tenants = Vec::new();
    let mut bindings = Vec::new();
    let mut seen = BTreeSet::new();
    loop {
        let page = store.offline_tenant_page(cursor.as_deref()).await?;
        let done = page.len() < 128;
        for tenant in page {
            let ns = &tenant.namespace_binding.namespace;
            let db = &tenant.namespace_binding.database;
            if !seen.insert(ns.clone())
                || !ns.starts_with("tns_")
                || !super::registry::storage::is_safe_identifier(ns)
                || !super::registry::storage::is_safe_identifier(db)
            {
                return Err(MemoryError::Unavailable(
                    "invalid or duplicate tenant namespace".into(),
                ));
            }
            cursor = Some(tenant.id.clone());
            match tenant.status {
                TenantStatus::Ready | TenantStatus::Suspended => {}
                TenantStatus::Purged if !actual.contains(ns) => continue,
                _ => {
                    return Err(MemoryError::Unavailable(
                        "unsettled tenant lifecycle or purged namespace still present".into(),
                    ));
                }
            }
            if !super::leases::migration::REPLICA_SCHEMA_RANGE.contains(&tenant.schema_version) {
                return Err(MemoryError::Unavailable("unsupported tenant schema".into()));
            }
            if !actual.remove(ns) {
                return Err(MemoryError::Unavailable("tenant namespace mismatch".into()));
            }
            engine.require_database(ns, db).await?;
            let client = engine.bind(&tenant).await?;
            let catalog = migrations::inspect_memory_catalog(&client, ns).await?;
            if !resuming {
                catalog.require_online()?;
            }
            if catalog.applied == 0 || catalog.pending > 0 {
                return Err(MemoryError::Unavailable(
                    "missing or unfinished tenant ledger".into(),
                ));
            }
            let binding = hex::encode(Sha256::digest(json!([tenant.id, ns, db]).to_string()));
            bindings.push(tenant.namespace_binding);
            tenants.push(json!({"binding_sha256":binding,"status":tenant.status,
                "schema_version":tenant.schema_version,"applied":catalog.applied,
                "inventory_sha256":client.inventory().await?.digest()}));
        }
        if done {
            break;
        }
    }
    require_empty_extras(
        engine,
        actual,
        &[
            ("main", "main"),
            (target.namespace.trim(), target.database.trim()),
        ],
    )
    .await?;
    let binding = hex::encode(Sha256::digest(
        json!([store.namespace(), store.database()]).to_string(),
    ));
    let mut registry = control.inventory().await?.without_journal();
    let registry_digest = registry.digest();
    let sessions = if grants["reset_sessions"] == true {
        Some(control.sessions_after_auth_reset().await?)
    } else {
        None
    };
    registry.expect_credential_upgrade(sessions);
    // Check credentials separately. Never let a permitted key backfill
    // authorize a policy, tenant, account or membership change.
    let protected = registry.digest_including(|name| {
        !matches!(
            name,
            "api_key"
                | "api_key_grant_upgrade"
                | "oidc_auth_time_upgrade"
                | "migration_ledger"
                | "memory_v4_maintenance_claim"
                | "memory_v4_maintenance_provenance"
        )
    });
    Ok(CheckedInventory {
        bindings,
        report: json!({
            "grant_upgrade": grants,
            "registry_binding_sha256": binding,
            "registry_sha256": registry_digest,
            "protected_registry_sha256": protected,
            "tenants": tenants,
        }),
    })
}

pub(crate) fn verify_grant_transition(
    before: &serde_json::Value,
    after: &serde_json::Value,
) -> Result<(), MemoryError> {
    let baseline = &before["grant_upgrade"];
    let result = &after["grant_upgrade"];
    if before["registry_binding_sha256"] != after["registry_binding_sha256"]
        || before["protected_registry_sha256"] != after["protected_registry_sha256"]
        || before["tenants"] != after["tenants"]
        || baseline["policy"] != result["policy"]
        || result["current_catalog"] != true
        || result["reset_sessions"] != false
        || result["legacy"] != false
        || baseline["expected_sha256"] != result["current_sha256"]
    {
        return Err(MemoryError::Unavailable(
            "credential transition differs from approved policy".into(),
        ));
    }
    Ok(())
}

pub(crate) fn upgrade_workspace(
    control: &SurrealTargetConfig,
    tenant: &SurrealTargetConfig,
    destination: &Path,
) -> Result<PathBuf, MemoryError> {
    preflight_existing(control, tenant)?;
    let (StorageTarget::Embedded(a), StorageTarget::Embedded(b)) =
        (classify_target(control)?, classify_target(tenant)?)
    else {
        return Err(MemoryError::ConfigInvalid(
            "offline preparation requires embedded stores".into(),
        ));
    };
    crate::operations::api::workspace(destination, &[&a, &b])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(url: String) -> SurrealTargetConfig {
        SurrealTargetConfig {
            url,
            username: "root".into(),
            password: "root".into(),
            database: "memory".into(),
            namespace: "main".into(),
        }
    }

    #[test]
    fn separate_local_paths_are_independent_storage_targets() {
        let directory = tempfile::tempdir().expect("temporary storage parent");
        let control_path = directory.path().join("control");
        let tenant_path = directory.path().join("tenant");

        let inventory = preflight(
            &target(format!("surrealkv://{}", control_path.display())),
            &target(format!("rocksdb://{}", tenant_path.display())),
        )
        .expect("separate local targets should be accepted");

        assert!(!inventory.share_control_engine_with_tenants);
        assert!(!control_path.exists());
        assert!(!tenant_path.exists());
    }

    #[test]
    fn mixed_local_and_remote_targets_use_independent_engines() {
        let directory = tempfile::tempdir().expect("temporary storage parent");
        let control_path = directory.path().join("control");

        let inventory = preflight(
            &target(format!("surrealkv://{}", control_path.display())),
            &target("wss://db.example.test".into()),
        )
        .expect("mixed local and remote targets should be accepted");

        assert!(!inventory.share_control_engine_with_tenants);
        assert!(!control_path.exists());
    }

    #[test]
    fn http_remote_urls_are_rejected_when_the_registry_connector_does_not_support_them() {
        let control = target("http://db.example.test".into());
        let tenant = target("https://db.example.test".into());

        let error = preflight(&control, &tenant)
            .expect_err("HTTP schemes must not pass preflight without a matching connector");

        assert!(
            error
                .to_string()
                .contains("unsupported SurrealDB storage URL scheme")
        );
    }

    #[cfg(unix)]
    #[test]
    fn store_paths_resolve_symlinks_before_parent_components() {
        use std::os::unix::fs::symlink;

        let directory = tempfile::tempdir().expect("temporary storage parent");
        let actual_parent = directory.path().join("actual").join("nested");
        std::fs::create_dir_all(&actual_parent).expect("create symlink target");
        let alias = directory.path().join("alias");
        symlink(&actual_parent, &alias).expect("create symlink");
        let control_path = alias.join("..").join("shared");
        let tenant_path = actual_parent
            .parent()
            .expect("parent directory")
            .join("shared");
        let control = target(format!("surrealkv://{}", control_path.display()));
        let mut tenant = target(format!("rocksdb://{}", tenant_path.display()));
        tenant.namespace = "tenant".into();
        tenant.database = "tenant".into();

        let inventory = preflight(&control, &tenant)
            .expect("paths resolving to one physical store should be recognized as aliases");

        assert!(inventory.share_control_engine_with_tenants);
    }

    #[test]
    fn identical_local_bindings_are_rejected_before_engine_connection() {
        let directory = tempfile::tempdir().expect("temporary storage parent");
        let path = directory.path().join("shared");
        let target = target(format!("surrealkv://{}", path.display()));

        let error = preflight(&target, &target)
            .expect_err("control and tenant cannot share one namespace/database binding");

        assert!(
            error
                .to_string()
                .contains("different namespace/database bindings")
        );
        assert!(!path.exists());
    }
}
