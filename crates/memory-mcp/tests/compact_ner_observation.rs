//! Opt-in dependency-component observation, not production scenario coverage.
use anno::{CrfNER, Model};
use serde_json::json;
use std::io::Write;

#[test]
#[ignore = "explicit local weights/corpus and create-new evidence journal"]
fn observe_compact_crf_candidates() {
    let model = CrfNER::with_weights(&std::env::var("COMPACT_NER_WEIGHTS").unwrap()).unwrap();
    let cases: Vec<serde_json::Value> = serde_json::from_slice(
        &std::fs::read(std::env::var("COMPACT_NER_CASES").unwrap()).unwrap(),
    )
    .unwrap();
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(std::env::var("COMPACT_NER_OUTPUT").unwrap())
        .unwrap();
    writeln!(
        output,
        "{}",
        json!({"event":"scheduled","ids":cases.iter().map(|c| &c["id"]).collect::<Vec<_>>()})
    )
    .unwrap();
    for case in cases {
        writeln!(output, "{}", json!({"event":"started","id":case["id"]})).unwrap();
        output.flush().unwrap();
        let start = std::time::Instant::now();
        let observed = match model.extract_entities(case["content"].as_str().unwrap(), None) {
            Ok(entities) => {
                json!({"status":"completed","candidates":entities.iter().map(|e|json!({"canonical_name":e.text,"entity_type":e.entity_type.to_string(),"aliases":[]})).collect::<Vec<_>>()})
            }
            Err(error) => json!({"status":"invalid","error":error.to_string()}),
        };
        writeln!(output, "{}", json!({"event":"terminal","id":case["id"],"observed":observed,"elapsed_ms":start.elapsed().as_millis()})).unwrap();
        output.flush().unwrap();
    }
}
