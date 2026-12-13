//! Offline primary store inspection. Only the private copy is opened by SurrealDB.
use crate::{
    MemoryError,
    config::SurrealConfig,
    storage::{SurrealDbClient, migrations},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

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

fn existing_store(path: &Path) -> Result<std::path::PathBuf, MemoryError> {
    let missing =
        || MemoryError::ConfigInvalid("inspection requires an existing SurrealKV store".into());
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
    lock.try_lock()
        .map_err(|_| MemoryError::Unavailable("stop all writers before inspection".into()))?;
    Ok(lock)
}

pub(crate) async fn inspect(
    source: &Path,
    destination: &Path,
    mut config: SurrealConfig,
) -> Result<Inspection, MemoryError> {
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
    config.data_dir = Some(destination.to_str().ok_or_else(invalid)?.to_owned());
    let failed =
        || MemoryError::Storage("offline copy failed; discard the incomplete destination".into());
    let digest = tree_digest(&source, Some(&destination)).map_err(|_| failed())?;
    if tree_digest(&destination, None).map_err(|_| failed())? != digest {
        return Err(failed());
    }
    drop(lock);
    inventory(config, digest).await
}

pub(crate) async fn verify(
    source: &Path,
    destination: &Path,
    mut config: SurrealConfig,
    manifest: &Path,
) -> Result<Inspection, MemoryError> {
    use std::io::Read;
    let invalid = || MemoryError::ConfigInvalid("invalid inspection report or binding".into());
    let file = fs::File::open(manifest).map_err(|_| invalid())?;
    if file.metadata().map_err(|_| invalid())?.len() > 16384 {
        return Err(invalid());
    }
    let expected: Inspection = serde_json::from_reader(file.take(16385)).map_err(|_| invalid())?;
    if expected.namespace != config.active_namespace().as_str()
        || expected.database != config.db_name
    {
        return Err(invalid());
    }
    let source = existing_store(source)?;
    let destination = existing_store(destination)?;
    if source.starts_with(&destination) || destination.starts_with(&source) {
        return Err(invalid());
    }
    let _lock = lock_store(&source)?;
    let digest = tree_digest(&source, None).map_err(|_| invalid())?;
    if hex::encode(digest) != expected.source_sha256 {
        return Err(MemoryError::Unavailable(
            "source changed since inspection".into(),
        ));
    }
    config.data_dir = Some(destination.to_str().ok_or_else(invalid)?.to_owned());
    let actual = inventory(config, digest).await?;
    if actual != expected {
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
    let inventory_sha256 = client.inventory_digest().await?;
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
