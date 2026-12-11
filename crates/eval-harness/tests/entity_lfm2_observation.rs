//! One registered observation of the existing native LFM2 provider.
//! Kept separate so prior Classic GLiNER captures retain their pinned producer bytes.
//! No release/default promotion or end-to-end resolve claim is made here.
use std::{io::Write, path::PathBuf, sync::Arc, time::Duration};

use memory_mcp::{
    config::GlinerDeviceKind,
    logging::StdoutLogger,
    service::{EntityExtractor, VagoLfm2EntityExtractor},
};
use serde_json::json;

#[tokio::test]
#[ignore = "explicit local checkpoint, create-new capture and external process deadline required"]
async fn observe_local_lfm2_candidates() {
    let output = std::env::var("ENTITY_PROVIDER_CAPTURE").expect("new output path");
    let model =
        PathBuf::from(std::env::var("ENTITY_PROVIDER_MODEL").expect("local model directory"));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .unwrap();
    let corpora = [
        (
            "role20",
            include_str!("../../../evals/corpora/entity-role-span-v1/cases.json"),
        ),
        (
            "legacy16",
            include_str!("../../../evals/corpora/entity-admission-multilingual-v1/cases.json"),
        ),
    ];
    let labels = vec!["person", "company", "location", "project"];
    writeln!(file, "{}", json!({"event":"scheduled","schema":"entity-provider-observation/v1","scheduled":36,"labels":labels,"threshold":0.5,"device":"cpu","provider":"sauerkraut-lfm2.5-gliner","batch_size":1,"max_batch_tokens":1536,"model_dir":model,"scope":"public provider candidates before resolve; no raw-logit/span or end-to-end claim"})).unwrap();
    file.flush().unwrap();
    let labels = labels.into_iter().map(str::to_owned).collect();
    let extractor = Arc::new(
        VagoLfm2EntityExtractor::new_with_runtime(
            &model,
            labels,
            0.5,
            1,
            1536,
            1,
            GlinerDeviceKind::Cpu,
            0,
            StdoutLogger::new("error"),
        )
        .unwrap(),
    );
    let mut faults = Vec::new();
    for (corpus, bytes) in corpora {
        let cases: Vec<serde_json::Value> = serde_json::from_str(bytes).unwrap();
        for case in cases {
            writeln!(
                file,
                "{}",
                json!({"event":"started","corpus":corpus,"id":case["id"]})
            )
            .unwrap();
            file.flush().unwrap();
            let content = case["content"].as_str().unwrap().to_owned();
            let extractor = Arc::clone(&extractor);
            let started = std::time::Instant::now();
            // The backend contains synchronous inference. Poll it outside the
            // timer's executor; the external process bound owns hard cleanup.
            let handle = tokio::runtime::Handle::current();
            let result = tokio::time::timeout(
                Duration::from_secs(20),
                tokio::task::spawn_blocking(move || {
                    handle.block_on(extractor.extract_candidates(&content))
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
            writeln!(file, "{}", json!({"event":"terminal","corpus":corpus,"id":case["id"],"elapsed_ms":started.elapsed().as_millis(),"observed":observed})).unwrap();
            file.flush().unwrap();
        }
    }
    assert!(faults.is_empty(), "faults retained: {faults:?}");
}
