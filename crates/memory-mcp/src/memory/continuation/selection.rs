//! Pin source order only after projection onto unambiguous, citable claims.
use super::Addressed;
use crate::MemoryError;
use crate::memory::{
    api::{
        PolicyTagVisibility, RECALL_SELECTION_LIMIT, RecallSelector, RecalledObservation,
        SourceRead, SubjectMatch,
    },
    episode_context_store::AssertionLookup,
    episode_store::ObservationSnapshot,
};

pub(super) struct Selection {
    pub(super) read: Addressed,
    pub(super) ids: Vec<String>,
    pub(super) query: Option<String>,
    pub(super) hints: Option<String>,
    pub(super) subject: Option<SubjectMatch>,
}

pub(super) async fn select(
    view: &ObservationSnapshot<'_>,
    access: &PolicyTagVisibility,
    selector: RecallSelector,
) -> Result<Selection, MemoryError> {
    let (query, hints) = match selector {
        RecallSelector::Ids(ids) => {
            return Ok(Selection {
                read: view.read_sources(access, &ids).await?,
                ids,
                query: None,
                hints: None,
                subject: None,
            });
        }
        RecallSelector::Hints { query, hints } => (query, Some(hints)),
        RecallSelector::AutomaticQuery(q)
        | RecallSelector::Query(q)
        | RecallSelector::ExpandedQuery(q) => (Some(q), None),
    };
    let topic = query
        .as_deref()
        .or(hints.as_deref())
        .ok_or_else(|| MemoryError::Validation("invalid recall query".into()))?;
    let mut found = view
        .search_sources(access, topic, RECALL_SELECTION_LIMIT)
        .await?;
    project_evidence(view, access, &mut found.selection.items).await?;
    let ids = found
        .selection
        .items
        .iter()
        .map(|item| item.source_id.clone())
        .collect();
    let read = SourceRead {
        selection: found.selection.items.into_iter().map(Some).collect(),
        conflicts: found.conflicts,
        snapshot: found.snapshot,
        effective_window: found.effective_window,
        limitations: found.limitations,
    };
    Ok(Selection {
        read,
        ids,
        query,
        hints,
        subject: Some(found.selection.subject),
    })
}

async fn project_evidence(
    view: &ObservationSnapshot<'_>,
    access: &PolicyTagVisibility,
    sources: &mut [RecalledObservation],
) -> Result<(), MemoryError> {
    // Substitute a citable assertion only when it preserves the entire
    // selected text. Never choose between competing projections.
    let ids = sources
        .iter()
        .map(|s| s.source_id.as_str())
        .collect::<Vec<_>>();
    let claims = view
        .visible_assertions(AssertionLookup::ForSources, &ids, access.allowed_tags())
        .await?;
    if claims.len() <= RECALL_SELECTION_LIMIT {
        for source in sources {
            let mut matching = claims.iter().filter(|c| {
                c.source == source.source_id
                    && c.content == source.content
                    && c.cites(&source.content)
            });
            if let Some(claim) = matching.next()
                && matching.next().is_none()
            {
                source.render_claim(claim);
            }
        }
    }
    Ok(())
}
