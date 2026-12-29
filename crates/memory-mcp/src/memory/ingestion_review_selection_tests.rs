use super::*;

fn item(id: &str) -> IngestionReviewItem {
    IngestionReviewItem {
        item_id: id.into(),
        status: "pending".into(),
        kind: "draft_fact".into(),
        fact_type: "note".into(),
        content: "content".into(),
        quote: "content".into(),
        source_episode: "episode:1".into(),
        entity_links: Vec::new(),
        confidence: 0.8,
        t_valid: Utc::now(),
        reason: None,
    }
}

#[test]
fn mixed_selection_does_not_mutate_known_items() {
    let mut items = vec![item("item:1")];
    let result = apply_ingestion_review_status(
        &mut items,
        &["item:1".into(), "missing".into()],
        "approved",
        None,
    );
    assert!(result.is_err());
    assert_eq!(items[0].status, "pending");
}

#[test]
fn duplicate_selection_receipt_contains_each_changed_item_once() {
    let mut items = vec![item("item:1")];
    let receipt = apply_ingestion_review_status(
        &mut items,
        &["item:1".into(), "item:1".into()],
        "approved",
        None,
    )
    .expect("valid selection");
    let value = serde_json::to_value(receipt).expect("serialize receipt");
    assert_eq!(value["updated_item_ids"], serde_json::json!(["item:1"]));
}

#[test]
fn unknown_rejection_does_not_mutate_known_items() {
    let mut items = vec![item("item:1")];
    let result = apply_ingestion_review_status(
        &mut items,
        &["item:1".into(), "missing".into()],
        "rejected",
        Some("reason"),
    );
    assert!(result.is_err());
    assert_eq!(items[0].status, "pending");
    assert_eq!(items[0].reason, None);
}

#[test]
fn repeated_status_does_not_claim_an_update() {
    let mut items = vec![item("item:1")];
    apply_ingestion_review_status(&mut items, &["item:1".into()], "approved", None)
        .expect("first approval");
    let receipt = apply_ingestion_review_status(&mut items, &["item:1".into()], "approved", None)
        .expect("repeat approval");
    assert!(receipt.updated_item_ids.is_empty());
}
