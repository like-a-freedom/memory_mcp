//! Correlate a database event with the recall step awaiting it. No query,
//! tenant, identifier or caller-controlled label belongs in this scope.
use crate::shared::observability::StageTimer;

tokio::task_local! {
    static RECALL_STAGE: &'static str;
}

#[derive(Clone, Copy)]
pub(crate) enum RecallStage {
    GrantCheck,
    GrantRecheck,
    Snapshot,
    IdentityLookup,
    StrictSearch,
    HintSearch,
    PartialSearch,
    AddressedSources,
    SourceContent,
    Assertions,
    Conflicts,
    HandleSave,
    HandleLookup,
}

impl RecallStage {
    pub(crate) async fn measure<F: Future>(self, read: F) -> F::Output {
        let stage = match self {
            Self::GrantCheck => "grant_check",
            Self::GrantRecheck => "grant_recheck",
            Self::Snapshot => "snapshot",
            Self::IdentityLookup => "identity_lookup",
            Self::StrictSearch => "strict_search",
            Self::HintSearch => "hint_search",
            Self::PartialSearch => "partial_search",
            Self::AddressedSources => "addressed_sources",
            Self::SourceContent => "source_content",
            Self::Assertions => "assertions",
            Self::Conflicts => "conflicts",
            Self::HandleSave => "handle_save",
            Self::HandleLookup => "handle_lookup",
        };
        RECALL_STAGE
            .scope(stage, async {
                let _timer = StageTimer::new("recall", stage);
                read.await
            })
            .await
    }
}

pub(crate) fn current() -> Option<&'static str> {
    RECALL_STAGE.try_with(|stage| *stage).ok()
}
