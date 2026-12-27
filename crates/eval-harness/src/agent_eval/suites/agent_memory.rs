use super::super::*;
use agent::{Action, AgentBackend, PublicTurn, session};
use serde_json::json;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    trials: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    id: String,
    statement: String,
    query: String,
    expected: String,
}
const FIXTURES: &str = include_str!("synthetic.json");
fn case(key: &Key) -> Result<Case> {
    serde_json::from_str::<Vec<Case>>(FIXTURES)?
        .into_iter()
        .find(|c| c.id == key.case)
        .ok_or("unknown synthetic case".into())
}
struct Script;
#[async_trait::async_trait]
impl AgentBackend for Script {
    async fn step(&mut self, turn: PublicTurn<'_>) -> Result<Action> {
        match (turn.tools, turn.previous) {
            ([Tool::Remember], None) => Ok(Action::Call(
                Tool::Remember,
                json!({"items":[{"content":turn.prompt}]}),
            )),
            ([Tool::Remember], Some(_)) => Ok(Action::Answer("done".into())),
            ([Tool::Recall], None) => Ok(Action::Call(Tool::Recall, json!({"query":turn.prompt}))),
            ([Tool::Recall], Some(reply)) => Ok(Action::Answer(
                reply["items"][0]["content"]
                    .as_str()
                    .unwrap_or("unknown")
                    .into(),
            )),
            _ => Err("unsupported script phase".into()),
        }
    }
}
pub struct AgentMemory;
#[async_trait::async_trait]
impl Suite for AgentMemory {
    fn id(&self) -> &'static str {
        "agent-memory-smoke"
    }
    fn grants(&self) -> &'static [Tool] {
        &[Tool::Remember, Tool::Recall]
    }
    fn mode(&self) -> EvalMode {
        EvalMode::EndToEnd
    }
    fn identity(&self) -> Value {
        json!({"version":1,"scorer":1,"backend":"script-v1","fixtures":FIXTURES})
    }
    fn cases(&self, config: Value) -> Result<Vec<(String, u32)>> {
        let n = serde_json::from_value::<Config>(config)?.trials;
        serde_json::from_str::<Vec<Case>>(FIXTURES)?
            .into_iter()
            .map(|c| {
                if c.statement.trim().is_empty()
                    || c.expected.trim().is_empty()
                    || c.query.trim().is_empty()
                    || c.query.contains(&c.expected)
                {
                    return Err("invalid synthetic case or exposed answer".into());
                }
                Ok((c.id, n))
            })
            .collect()
    }
    async fn execute(&self, t: &mut Trial<'_>, key: &Key, _: &Value) -> Result<()> {
        let task = case(key)?;
        session(t, "formation", Script, &task.statement, &[Tool::Remember]).await?;
        session(t, "recall", Script, &task.query, &[Tool::Recall]).await
    }
    fn grade(&self, events: &[Event], key: &Key, _: &Value) -> Result<CaseStatus> {
        let task = case(key)?;
        let [save, _, read, answer] = events else {
            return Ok(CaseStatus::QualityFailed);
        };
        let stored = &save.reply["results"][0];
        let item = &read.reply["items"][0];
        let ok = save.tool == Some(Tool::Remember)
            && stored["status"] == "stored"
            && stored["id"].is_string()
            && read.tool == Some(Tool::Recall)
            && read.request == json!({"query":task.query})
            && item["id"] == stored["id"]
            && item["content"] == task.expected
            && answer.reply == task.expected;
        Ok(if ok {
            CaseStatus::Passed
        } else {
            CaseStatus::QualityFailed
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn no_fact_no_answer() {
        let response = json!({"items":[]});
        let action = Script
            .step(PublicTurn {
                prompt: "Helios",
                tools: &[Tool::Recall],
                previous: Some(&response),
            })
            .await
            .unwrap();
        std::assert_matches!(action,Action::Answer(s) if s=="unknown");
    }
}
