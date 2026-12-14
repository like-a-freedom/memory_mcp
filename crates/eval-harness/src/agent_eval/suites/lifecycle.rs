use super::super::*;
use serde_json::json;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {}
pub struct Lifecycle;
const FACT: &str = "Atlas uses PostgreSQL.";
#[async_trait::async_trait]
impl Suite for Lifecycle {
    fn id(&self) -> &'static str {
        "mcp-lifecycle-smoke"
    }
    fn cases(&self, config: Value) -> Result<Vec<(String, u32)>> {
        serde_json::from_value::<Config>(config)?;
        Ok(vec![("withdraw".into(), 1)])
    }
    fn grants(&self) -> &'static [Tool] {
        &[Tool::Remember, Tool::Recall, Tool::Retract]
    }
    fn mode(&self) -> EvalMode {
        EvalMode::Lifecycle
    }
    fn identity(&self) -> Value {
        json!({"version":1,"scorer":1,"public":FACT,"oracle":"stored,rejected,visible,retracted,unavailable","backend":"direct"})
    }
    async fn execute(&self, t: &mut Trial<'_>, _: &Key, _: &Value) -> Result<()> {
        let r = t
            .call(
                Tool::Remember,
                json!({"items":[{"content":FACT},{"content":" "}]}),
            )
            .await?;
        let Some(id) = r["results"][0]["id"].as_str() else {
            return Ok(());
        };
        t.call(Tool::Recall, json!({"ids":[id]})).await?;
        t.call(
            Tool::Retract,
            json!({"ids":[id],"reason":"synthetic withdrawal"}),
        )
        .await?;
        t.call(Tool::Recall, json!({"ids":[id]})).await?;
        Ok(())
    }
    fn grade(&self, events: &[Event], _: &Key, _: &Value) -> Result<CaseStatus> {
        let [save, read, withdraw, verify] = events else {
            return Ok(CaseStatus::QualityFailed);
        };
        let first = &save.reply["results"][0];
        let id = &first["id"];
        let visible = &read.reply["items"][0];
        let withdrawn = &withdraw.reply["results"][0];
        let after = &verify.reply["items"][0];
        let ok = first["status"] == "stored"
            && id.is_string()
            && save.reply["results"][1]["error"]["code"] == "invalid_content"
            && visible["id"] == *id
            && visible["content"] == FACT
            && withdrawn["id"] == *id
            && withdrawn["status"] == "retracted"
            && verify.request == json!({"ids":[id]})
            && verify.reply["items"]
                .as_array()
                .is_some_and(|items| items.len() == 1)
            && after["status"] == "unavailable"
            && after.get("content").is_none();
        Ok(if ok {
            CaseStatus::Passed
        } else {
            CaseStatus::QualityFailed
        })
    }
}
