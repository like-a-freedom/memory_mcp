//! Public memory outcome observation. NER inventories are diagnostic only.
use memory_mcp::service::memory_container_shims::{
    memory_capabilities_assemble_context::AssembleContextCapability,
    memory_capabilities_extract::ExtractCapability, memory_capabilities_ingest::IngestCapability,
};
use serde_json::json;
use std::{
    io::Write,
    time::{Duration, Instant},
};

#[tokio::test]
#[ignore = "explicit create-new memory outcome journal and outer deadline required"]
async fn observe_source_backed_memory_outcomes() {
    let registration_text = std::env::var("MEMORY_IDENTITY_REGISTRATION")
        .map(|path| std::fs::read_to_string(path).unwrap())
        .unwrap_or_else(|_| {
            include_str!(
                "../../../evals/results/memory-identity-outcomes-2026-11-29/registration.json"
            )
            .to_owned()
        });
    let registration: serde_json::Value = serde_json::from_str(&registration_text).unwrap();
    let path = std::env::var("MEMORY_IDENTITY_CAPTURE").unwrap();
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .unwrap();
    writeln!(
        output,
        "{}",
        json!({"event":"scheduled", "registration":registration})
    )
    .unwrap();
    output.flush().unwrap();
    for source_type in registration["source_types"].as_array().unwrap() {
        let service = eval_harness::test_support::make_service().await;
        let mut episodes = Vec::new();
        for (index, source) in registration["sources"]
            .as_array()
            .unwrap()
            .iter()
            .chain(registration["distractors"].as_array().unwrap())
            .enumerate()
        {
            let start = Instant::now();
            let request = serde_json::from_value(json!({"source_type":source_type,"source_id":format!("memory-outcome-{index}"),"content":source,"t_ref":registration.get("ingest_reference").cloned().unwrap_or(json!("2026-11-29T10:00:00Z"))})).unwrap();
            let episode = tokio::time::timeout(
                Duration::from_secs(20),
                IngestCapability::ingest_from_service(&service, request, None),
            )
            .await
            .unwrap()
            .unwrap();
            let extraction = tokio::time::timeout(
                Duration::from_secs(20),
                ExtractCapability::extract_from_service(&service, &episode, None, None),
            )
            .await
            .unwrap()
            .unwrap();
            writeln!(output,"{}",json!({"event":"source", "source_type":source_type,"index":index,"episode":episode,"extraction":extraction,"elapsed_ms":start.elapsed().as_secs_f64()*1000.0})).unwrap();
            output.flush().unwrap();
            episodes.push(episode);
        }
        for (index, query) in registration["queries"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            writeln!(
                output,
                "{}",
                json!({"event":"started","source_type":source_type,"index":index})
            )
            .unwrap();
            output.flush().unwrap();
            let start = Instant::now();
            let source_index = registration
                .get("query_source_indices")
                .map_or(index, |indices| indices[index].as_u64().unwrap() as usize);
            let request =
                serde_json::from_value(json!({"query":query,"budget":registration["budget"],"as_of":registration.get("read_as_of")}))
                    .unwrap();
            let response = tokio::time::timeout(
                Duration::from_secs(20),
                AssembleContextCapability::assemble_context_from_service(&service, request),
            )
            .await;
            let observation = match response {
                Ok(Ok(items)) => json!({"status":"completed","items":items}),
                failure => json!({"status":"invalid","error":format!("{failure:?}")}),
            };
            writeln!(output,"{}",json!({"event":"terminal","source_type":source_type,"index":index,"expected_episode":episodes[source_index],"observed":observation,"elapsed_ms":start.elapsed().as_secs_f64()*1000.0})).unwrap();
            output.flush().unwrap();
        }
    }
}
