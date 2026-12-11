//! Explicit local observation, not an accuracy gate or an independent corpus.
use std::{io::Write, time::Duration};

use memory_mcp::{
    service::memory_container_shims::{
        memory_capabilities_extract::ExtractCapability,
        memory_capabilities_ingest::IngestCapability,
    },
    service::{AnnoEntityExtractor, EntityExtractor},
};
use serde_json::json;

#[tokio::test]
#[ignore = "explicit stage observation; create-new output and external process deadline required"]
async fn observe_ner_candidates_and_resolved_identities() {
    let output = std::env::var("ENTITY_STAGE_CAPTURE").expect("new JSONL output path");
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .unwrap();
    let corpus = match std::env::var("ENTITY_STAGE_CORPUS") {
        Ok(path) => std::fs::read_to_string(path).expect("read explicitly selected corpus"),
        Err(_) => {
            include_str!("../../../evals/corpora/entity-admission-multilingual-v1/cases.json")
                .to_owned()
        }
    };
    let cases: Vec<serde_json::Value> = serde_json::from_str(&corpus).unwrap();
    let ner = AnnoEntityExtractor::new().unwrap();
    writeln!(file, "{}", json!({"event":"scheduled","schema":"entity-stage-observation/v2","scheduled":cases.iter().map(|c| &c["id"]).collect::<Vec<_>>(),"provider":"anno","fingerprint":ner.fingerprint(),"boundary":"raw Anno detections and admitted candidates from one invocation; separate deterministic end-to-end extraction"})).unwrap();
    file.flush().unwrap();
    let mut faults = Vec::new();
    for case in cases {
        writeln!(file, "{}", json!({"event":"started","id":case["id"]})).unwrap();
        file.flush().unwrap();
        let content = case["content"].as_str().unwrap();
        let owned_content = content.to_owned();
        let candidates = tokio::time::timeout(
            Duration::from_secs(10),
            tokio::task::spawn_blocking(move || {
                memory_mcp::eval_support::observe_anno_candidates(&owned_content)
            }),
        )
        .await;
        let candidate_row = match candidates {
            Ok(Ok(Ok(observed))) => json!({"status":"completed","stages":observed}),
            failure => {
                faults.push(case["id"].clone());
                json!({"status":"invalid","error":format!("{failure:?}")})
            }
        };
        writeln!(
            file,
            "{}",
            json!({"event":"ner_terminal","id":case["id"],"observed":candidate_row})
        )
        .unwrap();
        file.flush().unwrap();
        let resolved = tokio::time::timeout(Duration::from_secs(20), async {
            let service = eval_harness::test_support::make_service().await;
            let request = serde_json::from_value(json!({"source_type":case["source_type"],"source_id":case["source_id"],"content":content,"t_ref":"2026-04-07T10:00:00Z"})).unwrap();
            let episode = IngestCapability::ingest_from_service(&service, request, None).await?;
            ExtractCapability::extract_from_service(&service, &episode, None, None).await
        }).await;
        let resolved_row = match resolved {
            Ok(Ok(result)) => json!({"status":"completed","result":result}),
            failure => {
                faults.push(case["id"].clone());
                json!({"status":"invalid","error":format!("{failure:?}")})
            }
        };
        writeln!(
            file,
            "{}",
            json!({"event":"resolved_terminal","id":case["id"],"observed":resolved_row})
        )
        .unwrap();
        file.flush().unwrap();
    }
    assert!(faults.is_empty(), "faults retained: {faults:?}");
}
