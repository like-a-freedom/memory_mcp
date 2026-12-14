//! Offline conversion of embedded HTTP stores. The registry fence remains
//! until every tenant has committed and reconciled its own local transaction.
use super::{
    HttpConfig, HttpProductionComposition, SurrealRegistryStore, SurrealTenantMigrations,
    read_inspection,
};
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
    MemoryError::Unavailable("HTTP conversion source, inventory or checkpoint mismatch".into())
}

fn isolated_copy(
    config: &HttpConfig,
    destination: &Path,
    resume: bool,
) -> Result<(HttpConfig, OfflineCopies), MemoryError> {
    let copies = copy_http_store(&config.control_db, &config.tenant_db, destination, resume)?;
    let mut copy = config.clone();
    copy.control_db.url.clone_from(&copies.control_url);
    copy.tenant_db.url.clone_from(&copies.tenant_url);
    Ok((copy, copies))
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
        store.upgrade_offline_grants().await?;
        super::shutdown_local(&store.privileged_engine()).await?;
        drop(store);
        let after = Self::inspect_agent_storage(&copy).await?;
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
            for (binding, row) in checked.bindings.iter().zip(tenants) {
                digests.push(migrations.map_offline_binding(binding, row).await?);
            }
            control.transaction_query("UPDATE ONLY agent_upgrade_journal:http SET phase='finalizing',digests=$digests;",
                Some(json!({"digests":digests}))).await?;
            digests
        };
        if digests.len() != checked.bindings.len() {
            return Err(mismatch());
        }
        for (binding, digest) in checked.bindings.iter().zip(&digests) {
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
