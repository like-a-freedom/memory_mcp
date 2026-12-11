//! Explicit component observation; labels and corpus are frozen by the caller.
use memory_mcp::service::{EntityExtractor, GlinerEntityExtractor};
use serde_json::json;
use std::{io::Write, path::PathBuf, sync::Arc, time::Duration};

#[tokio::test]
#[ignore = "local weights, frozen registration, create-new journal, external process deadline"]
async fn observe_registered_contextual_candidates() {
    let model = PathBuf::from(std::env::var("CONTEXTUAL_NER_MODEL").unwrap());
    let cases: Vec<serde_json::Value> = serde_json::from_slice(
        &std::fs::read(std::env::var("CONTEXTUAL_NER_CASES").unwrap()).unwrap(),
    )
    .unwrap();
    let labels: Vec<String> =
        serde_json::from_str(&std::env::var("CONTEXTUAL_NER_LABELS").unwrap()).unwrap();
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(std::env::var("CONTEXTUAL_NER_OUTPUT").unwrap())
        .unwrap();
    let extractor = Arc::new(GlinerEntityExtractor::new(&model, labels.clone(), 0.5).unwrap());
    writeln!(output, "{}", json!({"event":"scheduled","ids":cases.iter().map(|c| &c["id"]).collect::<Vec<_>>(),"labels":labels,"threshold":0.5,"scope":"public candidates; not resolve or default promotion"})).unwrap();
    output.flush().unwrap();
    let mut faults = Vec::new();
    for case in cases {
        writeln!(output, "{}", json!({"event":"started","id":case["id"]})).unwrap();
        output.flush().unwrap();
        let content = case["content"].as_str().unwrap().to_owned();
        let backend = Arc::clone(&extractor);
        let handle = tokio::runtime::Handle::current();
        let started = std::time::Instant::now();
        let result = tokio::time::timeout(
            Duration::from_secs(20),
            tokio::task::spawn_blocking(move || {
                handle.block_on(backend.extract_candidates(&content))
            }),
        )
        .await;
        let observed = match result {
            Ok(Ok(Ok(candidates))) => json!({"status":"completed","candidates":candidates}),
            error => {
                faults.push(case["id"].clone());
                json!({"status":"invalid","error":format!("{error:?}")})
            }
        };
        writeln!(output,"{}",json!({"event":"terminal","id":case["id"],"elapsed_ms":started.elapsed().as_millis(),"observed":observed})).unwrap();
        output.flush().unwrap();
    }
    assert!(faults.is_empty(), "faults retained: {faults:?}");
}
