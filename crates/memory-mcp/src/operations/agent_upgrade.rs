//! Offline primary store inspection. Only the private copy is opened by SurrealDB.
use crate::logging::upgrade as progress;
use crate::storage::{BoundDbClient, map_identity_pages, migrations::Inventory};
use crate::{
    MemoryError,
    config::SurrealConfig,
    storage::{SurrealDbClient, migrations},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, path::Path, sync::Arc};

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Inspection {
    namespace: String,
    database: String,
    source_sha256: String,
    inventory_sha256: String,
    applied: usize,
    unfinished: usize,
    missing: usize,
}

// A physical fingerprint for a stopped store. Frame each name and hash
// each subtree separately so changes in file boundaries cannot collide.
fn tree_digest(source: &Path, copy: Option<&Path>) -> std::io::Result<[u8; 32]> {
    if let Some(destination) = copy {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(destination)?;
    }
    let mut entries = fs::read_dir(source)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    let mut hash = Sha256::new();
    hash.update(b"memory-primary-tree-v1");
    for item in entries {
        let name = item.file_name();
        let bytes = name.as_encoded_bytes();
        hash.update((bytes.len() as u64).to_be_bytes());
        hash.update(bytes);
        let target = copy.map(|dir| dir.join(&name));
        let kind = item.file_type()?;
        if kind.is_dir() {
            hash.update(b"d");
            hash.update(tree_digest(&item.path(), target.as_deref())?);
        } else if kind.is_file() {
            hash.update(b"f");
            use std::io::{Read, Write};
            let mut input = fs::File::open(item.path())?;
            let mut output = target.map(fs::File::create_new).transpose()?;
            let mut file_hash = Sha256::new();
            let mut buf = vec![0u8; 64 * 1024];
            loop {
                let read = input.read(&mut buf)?;
                if read == 0 {
                    break;
                }
                file_hash.update(&buf[..read]);
                if let Some(file) = &mut output {
                    file.write_all(&buf[..read])?;
                }
            }
            if let Some(file) = output {
                file.sync_all()?;
            }
            hash.update(file_hash.finalize());
        } else {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
    }
    Ok(hash.finalize().into())
}

pub(crate) fn existing_store(path: &Path) -> Result<std::path::PathBuf, MemoryError> {
    let missing = || {
        progress::reason("store_missing");
        MemoryError::ConfigInvalid("inspection requires an existing SurrealKV store".into())
    };
    let source = path.canonicalize().map_err(|_| missing())?;
    if !source
        .join("manifest/00000000000000000000.manifest")
        .is_file()
    {
        return Err(missing());
    }
    Ok(source)
}

fn lock_store(source: &Path) -> Result<fs::File, MemoryError> {
    let lock = fs::File::open(source.join("LOCK"))
        .map_err(|_| MemoryError::Unavailable("source lock unavailable".into()))?;
    lock.try_lock().map_err(|_| {
        progress::reason("source_locked");
        MemoryError::Unavailable("stop all writers before inspection".into())
    })?;
    Ok(lock)
}

fn copy_store(
    source: &Path,
    destination: &Path,
    mut config: SurrealConfig,
) -> Result<(SurrealConfig, [u8; 32], fs::File), MemoryError> {
    let (path, digest, lock) = copy_offline_store(source, destination)?;
    config.data_dir = Some(path);
    Ok((config, digest, lock))
}

pub(crate) fn copy_offline_store(
    source: &Path,
    destination: &Path,
) -> Result<(String, [u8; 32], fs::File), MemoryError> {
    let source = existing_store(source)?;
    let lock = lock_store(&source)?;
    let invalid =
        || MemoryError::ConfigInvalid("choose a new destination outside the source store".into());
    let parent = destination.parent().ok_or_else(invalid)?;
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let parent = parent.canonicalize().map_err(|_| invalid())?;
    if parent.starts_with(&source) || destination.try_exists().map_err(|_| invalid())? {
        return Err(invalid());
    }
    let destination = parent.join(destination.file_name().ok_or_else(invalid)?);
    let path = destination.to_str().ok_or_else(invalid)?.to_owned();
    let failed = || {
        progress::reason("copy_failed");
        MemoryError::Storage("offline copy failed; discard the incomplete destination".into())
    };
    let digest = tree_digest(&source, Some(&destination)).map_err(|_| failed())?;
    if tree_digest(&destination, None).map_err(|_| failed())? != digest {
        return Err(failed());
    }
    Ok((path, digest, lock))
}

pub(crate) async fn inspect(
    source: &Path,
    destination: &Path,
    config: SurrealConfig,
) -> Result<Inspection, MemoryError> {
    progress::phase("copy");
    let (config, digest, _lock) = copy_store(source, destination, config)?;
    progress::phase("inspect_inventory");
    inventory(config, digest).await
}

pub(crate) async fn verify(
    source: &Path,
    destination: &Path,
    config: SurrealConfig,
    manifest: &Path,
) -> Result<Inspection, MemoryError> {
    let expected = read_report(&config, manifest)?;
    progress::phase("verify_inventory");
    let (config, digest, _lock) = existing_copy(source, destination, config, &expected)?;
    let actual = inventory(config, digest).await?;
    if actual != expected {
        progress::reason("inventory_mismatch");
        return Err(MemoryError::Unavailable("logical manifest mismatch".into()));
    }
    Ok(actual)
}

async fn inventory(config: SurrealConfig, digest: [u8; 32]) -> Result<Inspection, MemoryError> {
    let namespace = config.active_namespace().as_str().to_owned();
    let client = SurrealDbClient::connect(&config)
        .await
        .map_err(|_| MemoryError::Unavailable("cannot open the isolated copy".into()))?;
    let catalog = migrations::inspect_memory_catalog(&client, &namespace).await?;
    if catalog.applied + catalog.pending == 0 {
        return Err(MemoryError::Unavailable(
            "no memory ledger at the requested binding".into(),
        ));
    }
    let inventory_sha256 = client.inventory().await?.digest();
    client.shutdown().await?;
    Ok(Inspection {
        inventory_sha256,
        source_sha256: hex::encode(digest),
        namespace,
        database: config.db_name,
        applied: catalog.applied,
        unfinished: catalog.pending,
        missing: migrations::versioned_migrations().len() - catalog.applied - catalog.pending,
    })
}

pub(crate) fn open_report(path: &Path) -> Result<fs::File, MemoryError> {
    progress::phase("manifest");
    fs::File::open(path).map_err(|err| {
        progress::reason(if err.kind() == std::io::ErrorKind::NotFound {
            "manifest_missing"
        } else {
            "manifest_unreadable"
        });
        MemoryError::ConfigInvalid("cannot open inspection manifest".into())
    })
}

fn read_report(config: &SurrealConfig, manifest: &Path) -> Result<Inspection, MemoryError> {
    use std::io::Read;
    let invalid = || {
        progress::reason("manifest_invalid");
        MemoryError::ConfigInvalid("invalid inspection report or binding".into())
    };
    let file = open_report(manifest)?;
    if file.metadata().map_err(|_| invalid())?.len() > 16384 {
        return Err(invalid());
    }
    let expected: Inspection = serde_json::from_reader(file.take(16385)).map_err(|_| invalid())?;
    if expected.namespace != config.active_namespace().as_str()
        || expected.database != config.db_name
    {
        return Err(invalid());
    }
    Ok(expected)
}

fn existing_copy(
    source: &Path,
    destination: &Path,
    mut config: SurrealConfig,
    expected: &Inspection,
) -> Result<(SurrealConfig, [u8; 32], fs::File), MemoryError> {
    let (path, digest, lock) = open_offline_copy(source, destination)?;
    if hex::encode(digest) != expected.source_sha256 {
        return Err(MemoryError::Unavailable(
            "source changed since inspection".into(),
        ));
    }
    config.data_dir = Some(path);
    Ok((config, digest, lock))
}

pub(crate) fn open_offline_copy(
    source: &Path,
    destination: &Path,
) -> Result<(String, [u8; 32], fs::File), MemoryError> {
    let invalid = || MemoryError::ConfigInvalid("invalid inspection report or binding".into());
    let source = existing_store(source)?;
    let destination = existing_store(destination)?;
    if source.starts_with(&destination) || destination.starts_with(&source) {
        return Err(invalid());
    }
    let _lock = lock_store(&source)?;
    let digest = tree_digest(&source, None).map_err(|_| invalid())?;
    Ok((
        destination.to_str().ok_or_else(invalid)?.to_owned(),
        digest,
        _lock,
    ))
}

const MAPPINGS: [&str; 3] = [
    "agent_source_identity",
    "agent_assertion_identity",
    "agent_assertion_projection",
];

pub(crate) fn track_extensions(original: &Inventory) -> bool {
    let empty: [u8; 32] = Sha256::digest([]).into();
    original
        .tables()
        .any(|(name, data)| MAPPINGS.contains(&name) && *data != empty)
}

pub(crate) async fn verify_preserved(
    db: &SurrealDbClient,
    current: &Inventory,
    original: &Inventory,
) -> Result<(), MemoryError> {
    let empty: [u8; 32] = Sha256::digest([]).into();
    let protected = |(name, digest): &(&str, &[u8; 32])| {
        **digest != empty
            && !MAPPINGS.contains(name)
            && !matches!(
                *name,
                "agent_upgrade_journal"
                    | "script_migration"
                    | "memory_v4_maintenance_claim"
                    | "memory_v4_maintenance_provenance"
            )
    };
    let invalid = || {
        progress::reason("protected_records_changed");
        MemoryError::Unavailable("migration changed protected records".into())
    };
    if !original
        .tables()
        .filter(protected)
        .eq(current.tables().filter(protected))
    {
        return Err(invalid());
    }
    for (name, expected) in original
        .tables()
        .filter(|(name, data)| MAPPINGS.contains(name) && **data != empty)
    {
        if !current.tables().any(|entry| entry == (name, expected))
            && db.original_mapping_digest(name).await? != *expected
        {
            return Err(invalid());
        }
    }
    Ok(())
}

pub(crate) enum UpgradeMode<'a> {
    Rehearse,
    Convert(&'a Path),
    Resume(&'a Path),
}

pub(crate) async fn upgrade_copy(
    mode: UpgradeMode<'_>,
    source: &Path,
    destination: &Path,
    config: SurrealConfig,
    migrate: impl AsyncFn(&Arc<SurrealDbClient>, &str) -> Result<(), MemoryError>,
) -> Result<Inspection, MemoryError> {
    let expected = match mode {
        UpgradeMode::Rehearse => None,
        UpgradeMode::Convert(path) | UpgradeMode::Resume(path) => Some(read_report(&config, path)?),
    };
    progress::phase("copy");
    let (config, digest, _lock) = match (&mode, &expected) {
        (UpgradeMode::Resume(_), Some(report)) => {
            existing_copy(source, destination, config, report)?
        }
        _ => copy_store(source, destination, config)?,
    };
    let invalid = || {
        progress::reason("checkpoint_mismatch");
        MemoryError::Unavailable("invalid conversion journal or changed input".into())
    };
    if expected
        .as_ref()
        .is_some_and(|report| report.source_sha256 != hex::encode(digest))
    {
        return Err(invalid());
    }
    let ns = config.active_namespace().as_str();
    let db = Arc::new(
        SurrealDbClient::connect(&config)
            .await
            .map_err(|_| MemoryError::Unavailable("cannot open the isolated copy".into()))?,
    );
    let bound = BoundDbClient::new(db.clone(), ns);
    progress::phase("preflight");
    let current = db.inventory().await?;
    let has_journal = current
        .tables()
        .any(|(name, _)| name == "agent_upgrade_journal");
    if has_journal != matches!(mode, UpgradeMode::Resume(_)) {
        return Err(invalid());
    }

    let before = if let Some(report) = expected {
        let binding = serde_json::to_string(&report).map_err(|_| invalid())?;
        let target = migrations::versioned_migrations().len();
        let catalog = migrations::conversion_digest(db.migration_embedding_dimension(), []);
        if report.unfinished != 0
            || report.applied == 0
            || report.applied.checked_add(report.missing) != Some(target)
        {
            return Err(invalid());
        }
        if has_journal {
            let row = bound
                .select_one("agent_upgrade_journal:primary")
                .await?
                .ok_or_else(invalid)?;
            if row["binding"] != binding
                || row["target"] != target
                || row["format"] != 1
                || row["catalog_sha256"] != catalog
            {
                return Err(invalid());
            }
            let original: Inventory =
                serde_json::from_str(row["original"].as_str().ok_or_else(invalid)?)
                    .map_err(|_| invalid())?;
            if original.digest() != report.inventory_sha256 {
                return Err(invalid());
            }
            verify_preserved(&db, &current, &original).await?;
            original
        } else {
            if current.digest() != report.inventory_sha256
                || migrations::inspect_memory_catalog(&db, ns).await?.applied != report.applied
            {
                return Err(invalid());
            }
            let original = serde_json::to_string(&current).map_err(|_| invalid())?;
            bound.transaction_query("DEFINE TABLE agent_upgrade_journal SCHEMALESS;
                CREATE agent_upgrade_journal:primary SET format=1, track_extensions=$track, binding=$binding, original=$original, target=$target, catalog_sha256=$catalog, phase='schema';",
                Some(serde_json::json!({"track":track_extensions(&current),"binding":binding,"original":original,"target":target,"catalog":catalog}))).await?;
            current
        }
    } else {
        bound
            .transaction_query(
                "DEFINE TABLE agent_upgrade_journal SCHEMALESS;
            CREATE agent_upgrade_journal:primary SET track_extensions=$track, phase='schema';",
                Some(serde_json::json!({"track":track_extensions(&current)})),
            )
            .await?;
        current
    };
    let migrate_once = async || -> Result<(), MemoryError> {
        use crate::storage::v4_maintenance::{
            self, DatabaseRole, RecoveryAuthorization, V4CatalogIntent, V4MaintenancePort,
        };
        progress::phase("schema");
        let catalog = migrations::inspect_memory_catalog(&db, ns).await?;
        if catalog.applied == 0 || catalog.pending > 0 {
            return Err(MemoryError::Unavailable(
                "rehearsal requires a completed memory ledger".into(),
            ));
        }
        // A fresh v4 maintenance attempt changes the durable attempt ID.
        // On a current catalog verify readiness without starting another one.
        if catalog.applied != migrations::versioned_migrations().len()
            || db.read_provenance().await?.is_none()
        {
            migrate(&db, ns).await?;
        }
        v4_maintenance::preflight_v4_catalog_with_recovery(
            db.as_ref(),
            DatabaseRole::PrimaryMemory,
            false,
            false,
            V4CatalogIntent::Startup,
            RecoveryAuthorization::None,
        )
        .await?;
        migrations::verify_schema_postconditions(&db, ns).await?;
        map_identity_pages(&bound, true).await?;
        progress::phase("verify_links");
        bound.verify_identity_links().await
    };
    migrate_once().await?;
    let after = db.inventory().await?;
    verify_preserved(&db, &after, &before).await?;
    migrate_once().await?;
    if db.inventory().await? != after {
        return Err(MemoryError::Unavailable(
            "repeated migration changed the inventory".into(),
        ));
    }
    progress::phase("finalizing");
    let finalize = "DELETE recall_handle; REMOVE TABLE agent_upgrade_journal;";
    bound.transaction_query(finalize, None).await?;
    let after = after.finalized();
    drop(bound);
    db.shutdown().await?;
    drop(db);
    let result = inventory(config, digest).await?;
    if result.missing != 0 || result.unfinished != 0 || result.inventory_sha256 != after.digest() {
        return Err(MemoryError::Unavailable(
            "reopened inventory differs from rehearsal".into(),
        ));
    }
    Ok(result)
}

/// Reserve a private, fresh directory before touching any source. Never reuse
/// an interrupted run or allow a workspace under either input tree.
pub(crate) fn workspace(
    destination: &Path,
    sources: &[&Path],
) -> Result<std::path::PathBuf, MemoryError> {
    progress::phase("workspace");
    let invalid = || {
        progress::reason("invalid_destination");
        MemoryError::ConfigInvalid("choose a new directory outside the source store".into())
    };
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let root = parent
        .canonicalize()
        .map_err(|_| invalid())?
        .join(destination.file_name().ok_or_else(invalid)?);
    for source in sources {
        if root.starts_with(existing_store(source)?) {
            return Err(invalid());
        }
    }
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&root).map_err(|_| invalid())?;
    Ok(root)
}

pub(crate) fn save_report(
    root: &Path,
    name: &str,
    report: &impl Serialize,
) -> Result<std::path::PathBuf, MemoryError> {
    use std::io::Write;
    let failed = || {
        progress::reason("report_write_failed");
        MemoryError::Storage("cannot persist upgrade report".into())
    };
    let path = root.join(name);
    let bytes = serde_json::to_vec_pretty(report).map_err(|_| failed())?;
    let mut file = fs::File::create_new(&path).map_err(|_| failed())?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|_| failed())?;
    Ok(path)
}

pub(crate) fn ready(
    root: &Path,
    checked: usize,
    backup: [u8; 32],
    bindings: usize,
    reissue: usize,
) -> Result<serde_json::Value, MemoryError> {
    let report = serde_json::json!({"status":"READY","run_id":progress::run_id(),"withdrawal_reissue_count":reissue,"recall_checked":checked,"bindings":bindings,
        "backup_sha256":hex::encode(backup),"manifest":"converted.json","destination":"converted"});
    save_report(root, "ready.json", &report)?;
    Ok(report)
}

pub(crate) async fn prepare_primary(
    source: &Path,
    destination: &Path,
    config: SurrealConfig,
    migrate: impl AsyncFn(&Arc<SurrealDbClient>, &str) -> Result<(), MemoryError>,
) -> Result<serde_json::Value, MemoryError> {
    let root = workspace(destination, &[source])?;
    progress::step("backup");
    let backup = root.join("backup");
    let (_, digest, _lock) = copy_offline_store(source, &backup)?;
    progress::step("inspect");
    let restored = root.join("restored");
    let before = inspect(&backup, &restored, config.clone()).await?;
    let manifest = save_report(&root, "before.json", &before)?;
    progress::step("verify_restore");
    verify(&backup, &restored, config.clone(), &manifest).await?;
    for step in ["rehearse", "convert"] {
        progress::step(step);
        let target = root.join(if step == "convert" {
            "converted"
        } else {
            "rehearsal"
        });
        let result = upgrade_copy(
            UpgradeMode::Convert(&manifest),
            &backup,
            &target,
            config.clone(),
            &migrate,
        )
        .await?;
        let report = save_report(
            &root,
            if step == "convert" {
                "converted.json"
            } else {
                "rehearsal.json"
            },
            &result,
        )?;
        progress::phase("verify_inventory");
        verify(&backup, &target, config.clone(), &report).await?;
    }
    progress::step("recall");
    let (cfg, _, _guard) = existing_copy(&backup, &root.join("converted"), config, &before)?;
    let ns = cfg.active_namespace().as_str().to_owned();
    let client = Arc::new(SurrealDbClient::connect(&cfg).await?);
    let checked =
        crate::memory::api::verify_upgraded_recall(BoundDbClient::new(client.clone(), ns)).await;
    client.shutdown().await?;
    ready(&root, checked?, digest, 1, 0)
}
