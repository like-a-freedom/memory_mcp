//! Integration regressions through real extraction profiles and embedded storage.
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::json;

use crate::embedding::providers::DisabledEmbeddingProvider;
use crate::models::{AssembledContextItem, EntityCandidate};
use crate::service::memory_container_shims::{
    memory_capabilities_assemble_context::AssembleContextCapability,
    memory_capabilities_extract::ExtractCapability, memory_capabilities_ingest::IngestCapability,
    memory_capabilities_resolve::ResolveCapability,
};
use crate::service::{EntityExtractor, MemoryService, RegexEntityExtractor};
use crate::storage::{DbClient, SurrealDbClient};

async fn recall_profile_note(
    extractor: Arc<dyn EntityExtractor>,
    content: &str,
) -> Vec<AssembledContextItem> {
    let db = Arc::new(
        SurrealDbClient::connect_in_memory_with_namespaces(
            "source_profile",
            &["main".into()],
            "warn",
        )
        .await
        .unwrap(),
    );
    db.apply_migrations("main").await.unwrap();
    let service = MemoryService::new_with_embedding_provider(
        db,
        "main".into(),
        "warn".into(),
        50,
        100,
        Arc::new(DisabledEmbeddingProvider::new(
            crate::config::DEFAULT_EMBEDDING_DIMENSION,
        )),
        crate::config::DEFAULT_EMBEDDING_SIMILARITY_THRESHOLD,
        extractor,
    )
    .unwrap();
    ResolveCapability::resolve_from_service(
        &service,
        EntityCandidate {
            canonical_name: "Mara Hale".into(),
            entity_type: "person".into(),
            aliases: vec!["Observer 47".into()],
        },
        None,
    )
    .await
    .unwrap();
    let episode = IngestCapability::ingest_from_service(&service,
        serde_json::from_value(json!({"source_type":"document", "source_id":"profile-note", "content":content, "t_ref":"2026-11-29T10:00:00Z"})).unwrap(), None,
    ).await.unwrap();
    ExtractCapability::extract_from_service(&service, &episode, None, None)
        .await
        .unwrap();
    AssembleContextCapability::assemble_context_from_service(
        &service,
        serde_json::from_value(json!({"query":"Observer 47 solar power", "budget":10})).unwrap(),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn regex_profile_keeps_a_subjects_pronoun_continuation() {
    let items = recall_profile_note(
        Arc::new(RegexEntityExtractor::new().unwrap()),
        "Mara Hale runs a lab. She tracks solar power output.",
    )
    .await;
    assert_eq!(
        items.len(),
        1,
        "the deployed regex profile must retain the subject's continuation: {items:?}"
    );
}

struct HistoricalExtraction;

#[async_trait]
impl EntityExtractor for HistoricalExtraction {
    fn scheduling(&self) -> crate::knowledge::entity_extraction::NerScheduling {
        crate::knowledge::entity_extraction::NerScheduling::Inline
    }
    fn provider_name(&self) -> &'static str {
        "historical-regex-fixture"
    }
    async fn extract_candidates(
        &self,
        _: &str,
    ) -> Result<Vec<EntityCandidate>, crate::error::MemoryError> {
        Ok(vec![
            EntityCandidate {
                canonical_name: "Mara Hale".into(),
                entity_type: "person".into(),
                aliases: vec![],
            },
            EntityCandidate {
                canonical_name: "She".into(),
                entity_type: "technology".into(),
                aliases: vec![],
            },
        ])
    }
}

#[tokio::test]
async fn historical_pronoun_identity_does_not_change_source_attribution() {
    let items = recall_profile_note(
        Arc::new(HistoricalExtraction),
        "Mara Hale runs a lab. She tracks solar power output.",
    )
    .await;
    assert_eq!(
        items.len(),
        1,
        "previously extracted pronoun rows cannot erase the subject's continuation: {items:?}"
    );
}

#[tokio::test]
async fn a_real_named_technology_keeps_its_own_attribute() {
    let items = recall_profile_note(
        Arc::new(RegexEntityExtractor::new().unwrap()),
        "Mara Hale runs a lab. PostgreSQL tracks solar power output.",
    )
    .await;
    assert!(
        items.is_empty(),
        "a named technology remains a competing subject: {items:?}"
    );
}

#[tokio::test]
async fn an_explicitly_declared_subject_remains_authoritative_for_a_pronoun_spelling() {
    let items = recall_profile_note(
        Arc::new(HistoricalExtraction),
        "subject=She; predicate=tracks; object=solar power; target=Mara Hale",
    )
    .await;
    assert!(
        items.is_empty(),
        "an explicit subject declaration must not become Mara's continuation: {items:?}"
    );
}

#[tokio::test]
async fn an_all_caps_named_acronym_keeps_its_own_attribute() {
    let items = recall_profile_note(
        Arc::new(RegexEntityExtractor::new().unwrap()),
        "Mara Hale runs a lab. OUR tracks solar power output.",
    )
    .await;
    assert!(
        items.is_empty(),
        "an explicitly named acronym remains a competing subject: {items:?}"
    );
}
