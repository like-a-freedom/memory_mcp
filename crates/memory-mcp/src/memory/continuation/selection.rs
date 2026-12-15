//! Pin source order only after projection onto unambiguous, citable claims.
use super::Addressed;
use crate::MemoryError;
use crate::memory::{
    api::{PolicyTagVisibility, RecallSelector, RecalledObservation, SourceRead, SubjectMatch},
    episode_context_store::AssertionLookup,
    episode_store::ObservationSnapshot,
};

const SEARCH_LIMIT: usize = 64;

pub(super) struct Selection {
    pub(super) read: Addressed,
    pub(super) ids: Vec<String>,
    pub(super) search: Option<(String, SubjectMatch)>,
}

pub(super) async fn select(
    view: &ObservationSnapshot<'_>,
    access: &PolicyTagVisibility,
    selector: RecallSelector,
) -> Result<Selection, MemoryError> {
    match selector {
        RecallSelector::Ids(ids) => Ok(Selection {
            read: view.read_sources(access, &ids).await?,
            ids,
            search: None,
        }),
        RecallSelector::Query(query)
        | RecallSelector::AutomaticQuery(query)
        | RecallSelector::ExpandedQuery(query) => {
            let mut found = view.search_sources(access, &query, SEARCH_LIMIT).await?;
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
                search: Some((query, found.selection.subject)),
            })
        }
    }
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
    if claims.len() <= SEARCH_LIMIT {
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
