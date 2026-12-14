//! Only registered implementations can start a verifier. Submitted data is never a command.
use super::*;
use std::{fs, path::Path};

#[async_trait::async_trait]
pub trait Verifier: Sync {
    fn id(&self) -> &'static str;
    async fn verify(&self, input: &Path) -> Result<Value>;
}

pub async fn import(reg: &Registry, id: &str, input: &Path, output: &Path) -> Result<u8> {
    let Registered::External(verifier) = reg.get(id).ok_or("unknown suite")? else {
        return Err("native suite requires run".into());
    };
    if output.try_exists()? || !input.symlink_metadata()?.is_dir() {
        return Err("expected input directory and new output".into());
    }
    let report = verifier.verify(&input.canonicalize()?).await?;
    let bytes = serde_json::to_vec_pretty(&report)?;
    fs::create_dir(output)?;
    use std::io::Write;
    let pending = output.join(".pending");
    let mut file = fs::File::create_new(&pending)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    fs::rename(pending, output.join("result.json"))?;
    Ok(0)
}
