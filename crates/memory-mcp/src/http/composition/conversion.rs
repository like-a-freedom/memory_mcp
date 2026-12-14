//! Offline conversion of embedded HTTP stores. The registry fence remains
//! until every tenant has committed and reconciled its own local transaction.
use super::{
    HttpConfig, HttpProductionComposition, SurrealRegistryStore, SurrealTenantMigrations,
    read_inspection,
};
use crate::logging::upgrade as progress;
use crate::{
    MemoryError,
    http::storage_inventory::{
        OfflineCopies, copy_http_store, inspect_bindings, verify_grant_transition,
    },
    storage::{BoundDbClient, migrations, v4_maintenance::RecoveryAuthorization},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

fn mismatch() -> MemoryError {
    progress::reason("checkpoint_mismatch");
    MemoryError::Unavailable("HTTP conversion source, inventory or checkpoint mismatch".into())
}

fn isolated_copy(
    config: &HttpConfig,
    destination: &Path,
    resume: bool,
) -> Result<(HttpConfig, OfflineCopies), MemoryError> {
    progress::phase(if resume { "open_checkpoint" } else { "copy" });
    let copies = copy_http_store(&config.control_db, &config.tenant_db, destination, resume)?;
    Ok((copied_config(config, &copies), copies))
}

fn copied_config(config: &HttpConfig, copies: &OfflineCopies) -> HttpConfig {
    let mut copy = config.clone();
    copy.control_db.url.clone_from(&copies.control_url);
    copy.tenant_db.url.clone_from(&copies.tenant_url);
    copy
}

impl HttpProductionComposition {
    /// Apply only the approved registry transition on a new isolated restore.
    pub async fn upgrade_agent_grants(
        config: &HttpConfig,
        manifest: &Path,
        destination: &Path,
    ) -> Result<Value, MemoryError> {
        let expected = read_inspection(manifest)?;
        let (copy, _source_locks) = isolated_copy(config, destination, false)?;
        if Self::inspect_agent_storage(&copy).await? != expected {
            return Err(mismatch());
        }
        let store = SurrealRegistryStore::connect_existing_registry(&copy.control_db).await?;
        progress::phase("apply_grants");
        store.upgrade_offline_grants().await?;
        super::shutdown_local(&store.privileged_engine()).await?;
        drop(store);
        let after = Self::inspect_agent_storage(&copy).await?;
        progress::phase("verify_grants");
        verify_grant_transition(&expected, &after)?;
        Ok(after)
    }

    /// Rehearsal and conversion use the same path. Neither switches the live store.
    pub async fn convert_agent_storage(
        config: &HttpConfig,
        manifest: &Path,
        destination: &Path,
        resume: bool,
    ) -> Result<Value, MemoryError> {
        let expected = read_inspection(manifest)?;
        let (copy, copies) = isolated_copy(config, destination, resume)?;
        let store = SurrealRegistryStore::connect_existing_registry(&copy.control_db).await?;
        let engine = if copies.shared {
            store.privileged_engine()
        } else {
            SurrealRegistryStore::inspect_engine(&copy.tenant_db).await?
        };
        let db = store
            .privileged_engine()
            .bind_namespace(store.namespace(), store.database())
            .await?;
        let control = BoundDbClient::new(db.clone(), store.namespace());
        let target = migrations::conversion_digest(
            crate::config::DEFAULT_EMBEDDING_DIMENSION,
            crate::http::leases::migration::http_migrations().copied(),
        );
        let fingerprint = json!({
            "format": 1,
            "source": hex::encode(copies.source),
            "manifest": hex::encode(Sha256::digest(expected.to_string())),
            "target": target,
        });
        let journal = if resume {
            let row = control
                .select_one("agent_upgrade_journal:http")
                .await?
                .ok_or_else(mismatch)?;
            if row["fingerprint"] != fingerprint {
                return Err(mismatch());
            }
            row
        } else {
            Value::Null
        };
        progress::phase("preflight");
        let checked =
            inspect_bindings(&store, &engine, &copy.tenant_db, copies.shared, resume).await?;
        if (!resume && checked.report != expected)
            || checked.report["registry_sha256"] != expected["registry_sha256"]
            || checked.report["registry_binding_sha256"] != expected["registry_binding_sha256"]
        {
            return Err(mismatch());
        }
        let tenants = expected["tenants"].as_array().ok_or_else(mismatch)?;
        if tenants.len() != checked.bindings.len() {
            return Err(mismatch());
        }
        store.verify_registry_schema().await?;
        let migrations = SurrealTenantMigrations::new(engine.clone());
        for (i, binding) in checked.bindings.iter().enumerate() {
            let row = &checked.report["tenants"][i];
            if row["binding_sha256"] != tenants[i]["binding_sha256"] {
                return Err(mismatch());
            }
            if row == &tenants[i] {
                migrations
                    .preflight_target_for_maintenance(
                        &binding.namespace,
                        &binding.database,
                        RecoveryAuthorization::None,
                    )
                    .await?;
            }
        }
        if !resume {
            control
                .transaction_query(
                    "DEFINE TABLE agent_upgrade_journal SCHEMALESS;
                CREATE agent_upgrade_journal:http SET fingerprint=$fingerprint,phase='mapping';",
                    Some(json!({"fingerprint":fingerprint})),
                )
                .await?;
        }
        let digests = if journal["phase"] == "finalizing" {
            serde_json::from_value::<Vec<String>>(journal["digests"].clone())
                .map_err(|_| mismatch())?
        } else {
            if resume && journal["phase"] != "mapping" {
                return Err(mismatch());
            }
            let mut digests = Vec::new();
            for (index, (binding, row)) in checked.bindings.iter().zip(tenants).enumerate() {
                progress::tenant(index + 1, tenants.len());
                progress::phase("schema");
                digests.push(migrations.map_offline_binding(binding, row).await?);
            }
            control.transaction_query("UPDATE ONLY agent_upgrade_journal:http SET phase='finalizing',digests=$digests;",
                Some(json!({"digests":digests}))).await?;
            digests
        };
        if digests.len() != checked.bindings.len() {
            return Err(mismatch());
        }
        for (index, (binding, digest)) in checked.bindings.iter().zip(&digests).enumerate() {
            progress::tenant(index + 1, digests.len());
            progress::phase("finalizing");
            let tenant = engine
                .bind_namespace(&binding.namespace, &binding.database)
                .await?;
            let current = tenant.inventory().await?;
            if current.digest() == *digest {
                continue;
            }
            if current.finalized().digest() != *digest {
                return Err(mismatch());
            }
            let bound = BoundDbClient::new(tenant, &binding.namespace);
            bound
                .transaction_query(
                    "DELETE recall_handle; REMOVE TABLE agent_upgrade_journal;",
                    None,
                )
                .await?;
        }
        progress::tenant(0, digests.len());
        progress::phase("reconcile");
        let after = inspect_bindings(&store, &engine, &copy.tenant_db, copies.shared, true)
            .await?
            .report;
        if after["registry_sha256"] != expected["registry_sha256"]
            || after["tenants"].as_array().is_none_or(|rows| {
                rows.len() != digests.len()
                    || rows
                        .iter()
                        .zip(digests)
                        .any(|(row, digest)| row["inventory_sha256"] != digest)
            })
        {
            return Err(mismatch());
        }
        control
            .transaction_query("REMOVE TABLE agent_upgrade_journal", None)
            .await?;
        if !copies.shared {
            super::shutdown_local(&engine).await?;
        }
        db.shutdown().await?;
        drop(control);
        drop(db);
        drop(migrations);
        drop(engine);
        drop(store);
        if Self::inspect_agent_storage(&copy).await? != after {
            return Err(mismatch());
        }
        Ok(after)
    }
}

impl HttpProductionComposition {
    /// Prepare a cold HTTP copy. Neither the original nor the backup is opened
    /// by an engine. Hold both original file locks through the readiness check.
    pub async fn prepare_agent_storage(
        config: &HttpConfig,
        destination: &Path,
    ) -> Result<Value, MemoryError> {
        use crate::operations::api::{ready, save_report};
        let root = crate::http::storage_inventory::upgrade_workspace(
            &config.control_db,
            &config.tenant_db,
            destination,
        )?;
        progress::step("backup");
        let (backup, locks) = isolated_copy(config, &root.join("backup"), false)?;
        progress::step("inspect");
        let (restore, _guard) = isolated_copy(&backup, &root.join("restored"), false)?;
        let before = Self::inspect_agent_storage(&restore).await?;
        let original = save_report(&root, "before.json", &before)?;
        progress::step("verify_restore");
        Self::verify_agent_storage(&restore, &original, false).await?;
        let (source, manifest) = if before["grant_upgrade"]["current_catalog"] == true {
            (restore, original)
        } else {
            progress::step("upgrade-grants");
            let path = root.join("prepared");
            let after = Self::upgrade_agent_grants(&restore, &original, &path).await?;
            let report = save_report(&root, "prepared.json", &after)?;
            let (prepared, _locks) = isolated_copy(&restore, &path, true)?;
            Self::verify_agent_storage(&prepared, &original, true).await?;
            (prepared, report)
        };
        let convert = async |step: &'static str, name: &str| {
            progress::step(step);
            let path = root.join(name);
            let result = Self::convert_agent_storage(&source, &manifest, &path, false).await?;
            let report = save_report(&root, &format!("{name}.json"), &result)?;
            let (target, _locks) = isolated_copy(&source, &path, true)?;
            Self::verify_agent_storage(&target, &report, false).await?;
            Ok::<_, MemoryError>((target, result))
        };
        convert("rehearse", "rehearsal").await?;
        let (target, result) = convert("convert", "converted").await?;
        progress::step("recall");
        let (verified, checked) = Self::check_agent_restore(&target, true).await?;
        if verified != result {
            return Err(mismatch());
        }
        let tenants = result["tenants"].as_array().ok_or_else(mismatch)?.len();
        let reissue = before["grant_upgrade"]["withdrawal_reissue"]
            .as_array()
            .ok_or_else(mismatch)?
            .len();
        ready(&root, checked, locks.source, tenants, reissue)
    }
}
