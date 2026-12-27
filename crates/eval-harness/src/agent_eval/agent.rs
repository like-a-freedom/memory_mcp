//! A backend sees only the current public turn, never a trial or its oracle.
use super::*;
use tokio::time::Instant;
pub struct PublicTurn<'a> {
    pub prompt: &'a str,
    pub tools: &'a [Tool],
    pub previous: Option<&'a Value>,
}
#[cfg_attr(test, derive(Debug))]
pub enum Action {
    Call(Tool, Value),
    Answer(String),
}
#[async_trait::async_trait]
pub trait AgentBackend: Send {
    async fn step(&mut self, turn: PublicTurn<'_>) -> Result<Action>;
}
pub fn authorize(grants: &[Tool], requested: &[Tool]) -> Result<()> {
    if requested.iter().any(|t| !grants.contains(t)) {
        return Err("unavailable phase tool".into());
    }
    Ok(())
}
pub async fn session(
    t: &mut Trial<'_>,
    phase: &'static str,
    mut backend: impl AgentBackend,
    prompt: &str,
    tools: &[Tool],
) -> Result<()> {
    authorize(t.allowed, tools)?;
    t.actor = "agent";
    t.phase = phase;
    let mut previous = None;
    for _ in 0..16 {
        let start = Instant::now();
        let turn = PublicTurn {
            prompt,
            tools,
            previous: previous.as_ref(),
        };
        match backend.step(turn).await? {
            Action::Call(tool, args) => {
                authorize(tools, &[tool])?;
                previous = Some(t.call(tool, args).await?);
            }
            Action::Answer(answer) => {
                t.record(None, Value::from(prompt), Value::from(answer), start)?;
                t.actor = "verifier";
                t.phase = "direct";
                return Ok(());
            }
        }
    }
    Err("agent step budget exhausted".into())
}
