#[test]
fn observation_retains_numeric_detections_excluded_from_identities() {
    let observed = memory_mcp::eval_support::observe_anno_candidates("The total is $125.").unwrap();
    assert!(!observed["raw"].as_array().unwrap().is_empty());
    assert!(observed["candidates"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn observation_preserves_public_extractor_results() {
    use memory_mcp::service::{AnnoEntityExtractor, EntityExtractor};
    let content = "Mira Bennett met NASA.";
    let direct = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates(content)
        .await
        .unwrap();
    assert!(!direct.is_empty());
    let observed = memory_mcp::eval_support::observe_anno_candidates(content).unwrap();
    assert_eq!(
        observed["candidates"],
        serde_json::to_value(direct).unwrap()
    );
}

#[test]
fn observation_binds_detection_to_unicode_scalar_source_range() {
    let observed =
        memory_mcp::eval_support::observe_anno_candidates("данные: Mira Bennett met NASA.")
            .unwrap();
    let person = observed["raw"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["text"] == "Mira Bennett")
        .expect("named person detected");
    assert_eq!(person["start_scalar"], 8);
    assert_eq!(person["end_scalar"], 20);
}

#[test]
fn observation_exposes_backend_confidence_without_suppressing_detections() {
    let observed =
        memory_mcp::eval_support::observe_anno_candidates("Das Gerät wiegt 17 kg.").unwrap();
    let noun_phrase = observed["raw"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["text"] == "Das Gerät")
        .expect("retain the detected false identity for diagnosis");
    assert_eq!(noun_phrase["confidence"].as_f64(), Some(0.6));
    assert_eq!(observed["candidates"][0]["canonical_name"], "Das Gerät");
}
