use super::*;

struct Reader(Option<crate::models::Episode>);

#[async_trait::async_trait]
impl ObservationReader for Reader {
    async fn load_processing(&self, _: &str) -> Result<Option<ObservationProcessing>, MemoryError> {
        Ok(None)
    }

    async fn read_observation(
        &self,
        _: &[String],
        id: &str,
    ) -> Result<Option<ObservationCandidate>, MemoryError> {
        Ok(self.0.clone().map(|episode| ObservationCandidate {
            attribution: Default::default(),
            recorded_at: None,
            episode,
            source_id: id.to_owned(),
            processing: None,
        }))
    }
}

struct Visibility(bool);
#[async_trait::async_trait]
impl ObservationVisibility for Visibility {
    async fn may_read(&self, _source: &crate::models::Episode) -> Result<bool, MemoryError> {
        Ok(self.0)
    }
}

fn source() -> crate::models::Episode {
    crate::models::Episode {
        episode_id: "episode:private-internal-id".into(),
        source_type: "observation".into(),
        source_id: "internal-source".into(),
        content: "original".into(),
        t_ref: None,
        t_ingested: chrono::Utc::now(),
        scope: String::new(),
        visibility_scope: String::new(),
        policy_tags: vec!["private".into()],
        source_lineage: None,
        source_context: None,
    }
}

#[tokio::test]
async fn search_rechecks_visibility_before_returning_a_storage_candidate() {
    struct Search;
    #[async_trait::async_trait]
    impl ObservationSearch for Search {
        async fn lookup_identities(
            &self,
            _: &[&str],
            _: &[String],
        ) -> Result<Vec<IdentityEvidence>, MemoryError> {
            Ok(vec![])
        }
        async fn search_observations(
            &self,
            _: &str,
            _: &[String],
            _: Option<&IdentityEvidence>,
            _: Option<&str>,
            _: usize,
        ) -> Result<Vec<ObservationCandidate>, MemoryError> {
            Ok(vec![ObservationCandidate {
                attribution: Default::default(),
                recorded_at: None,
                processing: None,
                source_id: "src_private".into(),
                episode: source(),
            }])
        }
    }
    let results = search_observations(
        &Search,
        &PolicyTagVisibility::new(vec!["public".into()]),
        "original",
        1,
    )
    .await
    .expect("search")
    .items;
    assert!(results.is_empty());
}

#[tokio::test]
async fn blank_search_is_rejected_before_storage_access() {
    struct Search;
    #[async_trait::async_trait]
    impl ObservationSearch for Search {
        async fn lookup_identities(
            &self,
            _: &[&str],
            _: &[String],
        ) -> Result<Vec<IdentityEvidence>, MemoryError> {
            Ok(vec![])
        }
        async fn search_observations(
            &self,
            _: &str,
            _: &[String],
            _: Option<&IdentityEvidence>,
            _: Option<&str>,
            _: usize,
        ) -> Result<Vec<ObservationCandidate>, MemoryError> {
            panic!("blank query must not access storage")
        }
    }
    let result = search_observations(&Search, &PolicyTagVisibility::new(vec![]), " \n", 1).await;
    assert!(matches!(result, Err(MemoryError::Validation(_))));
}

#[tokio::test]
async fn addressed_read_preserves_unknown_time_and_returns_public_identity() {
    let result = recall_observation(&Reader(Some(source())), &Visibility(true), "src_public")
        .await
        .expect("read")
        .expect("available");
    assert_eq!(result.source_id, "src_public");
    assert_eq!(result.content, "original");
    assert_eq!(result.observed_at, None);
}

#[tokio::test]
async fn restricted_and_missing_sources_have_the_same_outcome() {
    let restricted = recall_observation(&Reader(Some(source())), &Visibility(false), "src_public")
        .await
        .expect("restricted lookup");
    let absent = recall_observation(&Reader(None), &Visibility(false), "src_public")
        .await
        .expect("missing lookup");
    assert_eq!(restricted, absent);
}

#[tokio::test]
async fn visibility_failure_never_returns_source_content() {
    struct Unavailable;
    #[async_trait::async_trait]
    impl ObservationVisibility for Unavailable {
        async fn may_read(&self, _: &crate::models::Episode) -> Result<bool, MemoryError> {
            Err(MemoryError::Storage("visibility unavailable".into()))
        }
    }
    let result = recall_observation(&Reader(Some(source())), &Unavailable, "src_public").await;
    assert!(matches!(result, Err(MemoryError::Storage(_))));
}
