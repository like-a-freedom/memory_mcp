use memory_mcp::service::{AnnoEntityExtractor, EntityExtractor};

#[tokio::test]
async fn a_typed_storage_quantity_does_not_create_a_unit_company() {
    let entities = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("The upload size is 16 KB.")
        .await
        .unwrap();
    assert!(entities.is_empty(), "{entities:?}");
}

#[tokio::test]
async fn a_unit_spelling_used_as_a_named_company_remains_an_identity() {
    let entities = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("The company KB signed the agreement.")
        .await
        .unwrap();
    assert!(
        entities.iter().any(|e| e.canonical_name == "KB"),
        "{entities:?}"
    );
}

#[tokio::test]
async fn a_company_mention_after_a_staff_count_is_not_a_storage_quantity() {
    let entities = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("We spoke with 16 KB employees.")
        .await
        .unwrap();
    assert!(
        entities.iter().any(|e| e.canonical_name == "KB"),
        "{entities:?}"
    );
}

#[tokio::test]
async fn a_numeric_previous_sentence_does_not_change_the_next_company() {
    let entities = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("The batch ID is 16.\nKB, the supplier, signed the contract.")
        .await
        .unwrap();
    assert!(
        entities.iter().any(|e| e.canonical_name == "KB"),
        "{entities:?}"
    );
}

#[tokio::test]
async fn a_numeric_previous_field_does_not_change_the_next_company() {
    let entities = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("Batch ID: 16\nKB, the supplier, signed the contract.")
        .await
        .unwrap();
    assert!(
        entities.iter().any(|e| e.canonical_name == "KB"),
        "{entities:?}"
    );
}

#[tokio::test]
async fn a_same_line_numeric_sentence_does_not_change_the_next_company() {
    let entities = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("The batch ID is 16. KB, the supplier, signed the contract.")
        .await
        .unwrap();
    assert!(
        entities.iter().any(|e| e.canonical_name == "KB"),
        "{entities:?}"
    );
}

#[tokio::test]
async fn a_percentage_modifier_does_not_erase_the_named_organization() {
    let entities = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("NASA is 60% funded by public grants.")
        .await
        .unwrap();
    assert!(
        entities
            .iter()
            .any(|entity| entity.canonical_name == "NASA"),
        "a percentage modifying the funding predicate does not define a metric: {entities:?}"
    );
}

#[tokio::test]
async fn a_closed_percentage_predicate_still_excludes_a_metric_label() {
    let entities = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("GTP is 98.2%.")
        .await
        .unwrap();
    assert!(entities.is_empty(), "{entities:?}");
}

#[tokio::test]
async fn a_percentage_metric_before_a_comma_still_excludes_its_label() {
    let entities = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("GTP is 98.2%, above target.")
        .await
        .unwrap();
    assert!(entities.is_empty(), "{entities:?}");
}

#[tokio::test]
async fn a_parenthesized_percentage_metric_still_excludes_its_label() {
    let entities = AnnoEntityExtractor::new()
        .unwrap()
        .extract_candidates("(GTP is 98.2%)")
        .await
        .unwrap();
    assert!(entities.is_empty(), "{entities:?}");
}
