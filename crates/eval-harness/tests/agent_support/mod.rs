use std::io::{self, Read, Seek};
use std::process::{Output, Stdio};
use std::time::Duration;
use tokio::process::Command;

pub trait BoundedOutput {
    fn bounded_output(&mut self) -> io::Result<Output>;
}

impl BoundedOutput for Command {
    fn bounded_output(&mut self) -> io::Result<Output> {
        // Files cannot fill a pipe while the parent waits for termination.
        let mut stdout = tempfile::tempfile()?;
        let mut stderr = tempfile::tempfile()?;
        self.stdin(Stdio::null())
            .stdout(stdout.try_clone()?)
            .stderr(stderr.try_clone()?);
        let status = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?
            .block_on(async {
                let mut child = self.kill_on_drop(true).spawn()?;
                match tokio::time::timeout(Duration::from_secs(120), child.wait()).await {
                    Ok(status) => status,
                    Err(_) => {
                        child.kill().await?;
                        Err(io::Error::new(
                            io::ErrorKind::TimedOut,
                            "evaluator exceeded 120 seconds",
                        ))
                    }
                }
            })?;
        let read = |file: &mut std::fs::File| -> io::Result<Vec<u8>> {
            file.rewind()?;
            let mut bytes = vec![];
            file.read_to_end(&mut bytes)?;
            Ok(bytes)
        };
        Ok(Output {
            status,
            stdout: read(&mut stdout)?,
            stderr: read(&mut stderr)?,
        })
    }
}
