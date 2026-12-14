use super::*;
use serde_json::json;
use std::{
    fs::{self, File},
    io::Write,
    path::Path,
    time::Duration,
};
use tokio::time::{Instant, timeout, timeout_at};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub actor: String,
    pub phase: String,
    pub tool: Option<Tool>,
    pub request: Value,
    pub reply: Value,
    pub duration_ms: u64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trace {
    pub key: Key,
    pub events: Vec<Event>,
    pub catalog: Option<String>,
    pub failure: Option<String>,
    pub duration_ms: u64,
}
pub struct Trial<'a> {
    server: &'a mut Server,
    pub allowed: &'a [Tool],
    pub actor: &'static str,
    pub phase: &'static str,
    trace: &'a mut Trace,
    journal: &'a mut File,
}
fn append(journal: &mut File, entry: Value) -> Result<()> {
    serde_json::to_writer(&mut *journal, &entry)?;
    journal.write_all(b"\n")?;
    journal.flush()?;
    Ok(())
}
impl Trial<'_> {
    pub fn record(
        &mut self,
        tool: Option<Tool>,
        request: Value,
        reply: Value,
        start: Instant,
    ) -> Result<()> {
        let event = Event {
            actor: self.actor.into(),
            phase: self.phase.into(),
            tool,
            request,
            reply,
            duration_ms: start.elapsed().as_millis() as u64,
        };
        append(self.journal, json!({"event":event}))?;
        self.trace.events.push(event);
        Ok(())
    }
    pub async fn call(&mut self, tool: Tool, args: Value) -> Result<Value> {
        if !self.allowed.contains(&tool) || self.trace.events.len() >= 32 {
            return Err("tool not permitted or budget exhausted".into());
        }
        let start = Instant::now();
        append(
            self.journal,
            json!({"phase":self.phase,"actor":self.actor,"tool":tool,"arguments":args}),
        )?;
        let reply = self.server.call(tool, &args).await?;
        self.record(Some(tool), args, reply.clone(), start)?;
        Ok(reply)
    }
}
pub async fn capture(
    suite: &dyn Suite,
    config: &Value,
    key: Key,
    dir: &Path,
    binary: &Path,
    deadline: Instant,
    journal: &mut File,
) -> Result<Trace> {
    let start = Instant::now();
    let deadline = deadline.min(start + Duration::from_secs(60));
    let mut trace = Trace {
        key: key.clone(),
        events: vec![],
        catalog: None,
        failure: None,
        duration_ms: 0,
    };
    append(journal, json!({"start":key,"attempt":1}))?;
    if start >= deadline {
        trace.failure = Some("run deadline exhausted".into());
        return Ok(trace);
    }
    let store = dir.join("store");
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&store)?;
    let grants = suite.grants();
    let result = match Server::start(binary, &store, grants) {
        Err(e) => Err(e),
        Ok(mut server) => {
            let work = async {
                let catalog = server.discover(grants).await?;
                trace.catalog = Some(report::digest(&catalog)?);
                let mut trial = Trial {
                    server: &mut server,
                    allowed: grants,
                    actor: "verifier",
                    phase: "direct",
                    trace: &mut trace,
                    journal,
                };
                suite.execute(&mut trial, &key, config).await
            };
            let result = tokio::select! {
                value = timeout_at(deadline, work) => value.unwrap_or_else(|_|Err("trial deadline exceeded".into())),
                _ = tokio::signal::ctrl_c() => Err("interrupted".into()),
            };
            match timeout(Duration::from_secs(5), server.close()).await {
                Ok(Ok(())) => result,
                _ => Err("server cleanup failed".into()),
            }
        }
    };
    let result = if fs::remove_dir_all(store).is_err() {
        Err("store cleanup failed".into())
    } else {
        result
    };
    trace.duration_ms = start.elapsed().as_millis() as u64;
    if let Err(e) = result {
        trace.failure = Some(e.to_string())
    }
    append(journal, json!({"finished":key,"failure":trace.failure}))?;
    Ok(trace)
}
