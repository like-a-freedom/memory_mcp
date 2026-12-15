//! Render evidence and enforce the serialized response budget.
use super::{Addressed, Cursor, Handle, RecallPages, invalid_cursor};
use crate::MemoryError;
use crate::memory::api::{
    EvidenceWindow, RecallDetail, RecalledObservation, SourceLimitation, SubjectMatch,
};
use crate::memory::retrieval::PreviewTerms;

pub struct SourcePage {
    pub subject: Option<SubjectMatch>,
    pub read: Addressed,
    /// Previewing later sources does not consume any selection positions.
    pub other_matches: Vec<RecalledObservation>,
    pub snapshot: String,
    pub cursor: Option<String>,
    pub start_index: usize,
    pub source_offset: usize,
    /// Unicode scalar offset at the cursor. Zero starts the next selection position.
    pub next_source_offset: Option<usize>,
}

const MAX_PAYLOAD: usize = 32 * 1024;
// Approximate matches can fill the entire byte budget with weak leads.
// Expose a shortlist, retaining the pinned order behind the cursor.
const HINT_PAGE_SIZE: usize = 8;

// Conflicts repeat on each page. Keep pairs intact and leave space for
// the selected source, its attribution, citation and a continuation.
fn bound_conflicts(read: &mut Addressed, detail: RecallDetail) {
    let mut remaining = MAX_PAYLOAD / 4;
    let mut clipped = false;
    let mut kept = 0;
    for pair in &mut read.conflicts {
        for side in pair.iter_mut() {
            if let Some(quote) = &mut side.quote {
                let (prefix, _) = crate::memory::retrieval::bounded_prefix(
                    quote,
                    detail.scalar_limit(),
                    MAX_PAYLOAD / 10,
                );
                clipped |= prefix.len() < quote.len();
                quote.truncate(prefix.len());
            }
        }
        let bytes = serde_json::json!(pair).to_string().len() + 1;
        let Some(left) = remaining.checked_sub(bytes) else {
            break;
        };
        remaining = left;
        kept += 1;
    }
    if kept < read.conflicts.len() {
        read.conflicts.truncate(kept);
        if !read.limitations.contains(&SourceLimitation::Truncated) {
            read.limitations.push(SourceLimitation::Truncated);
        }
    }
    if clipped
        && !read
            .limitations
            .contains(&SourceLimitation::IncompleteCitation)
    {
        read.limitations.push(SourceLimitation::IncompleteCitation);
    }
}

fn too_large() -> MemoryError {
    MemoryError::Validation("Recall metadata exceeds the page budget. Narrow the selection.".into())
}

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(untagged)]
enum PublicItem<'a> {
    Observation(&'a RecalledObservation),
    Missing(Missing),
}

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Missing {
    Unavailable,
}

fn public_item(item: Option<&RecalledObservation>) -> PublicItem<'_> {
    item.map_or(
        PublicItem::Missing(Missing::Unavailable),
        PublicItem::Observation,
    )
}

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
enum Coverage {
    Complete,
    Partial,
}

#[derive(serde::Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RecallPayload<'a> {
    items: Vec<PublicItem<'a>>,
    /// Previews of later query hits. The cursor still continues the first
    /// source. Read selected ids at this snapshot and window for full text.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    other_matches: &'a [RecalledObservation],
    coverage: Coverage,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    limitations: &'a [SourceLimitation],
    snapshot: &'a str,
    valid_at: chrono::DateTime<chrono::Utc>,
    known_at: chrono::DateTime<chrono::Utc>,
    start_index: usize,
    source_offset: usize,
    /// Positive continues this source, zero advances to the next position.
    #[serde(skip_serializing_if = "Option::is_none")]
    next_source_offset: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    window: Option<EvidenceWindow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subject: Option<&'a SubjectMatch>,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    conflicts: &'a [[crate::memory::api::ConflictQuote; 2]],
    #[serde(skip_serializing_if = "Option::is_none")]
    cursor: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    guidance: Option<String>,
}

impl SourcePage {
    fn envelope(&self) -> RecallPayload<'_> {
        let read = &self.read;
        RecallPayload {
            items: vec![],
            other_matches: &self.other_matches,
            coverage: if read.limitations.is_empty() {
                Coverage::Complete
            } else {
                Coverage::Partial
            },
            limitations: &read.limitations,
            snapshot: &self.snapshot,
            valid_at: read.snapshot.valid_at,
            known_at: read.snapshot.known_at,
            start_index: self.start_index,
            source_offset: self.source_offset,
            next_source_offset: self.next_source_offset,
            window: read.effective_window,
            subject: self
                .subject
                .as_ref()
                .filter(|s| !matches!(s, SubjectMatch::Unbound)),
            conflicts: &read.conflicts,
            cursor: self.cursor.as_deref(),
            guidance: self.guidance(),
        }
    }

    fn guidance(&self) -> Option<String> {
        let read = &self.read;
        if read.limitations.contains(&SourceLimitation::AmbiguousAxis) {
            return Some("Date range not applied. Repeat the selection with the snapshot and set window.axis to observation, recording or event.".into());
        }
        let unbound = matches!(self.subject, Some(SubjectMatch::Unbound));
        let discovery = read.limitations.contains(&SourceLimitation::SearchHints);
        let partial_only = read
            .limitations
            .contains(&SourceLimitation::PartialMatchesOnly);
        let empty_query = unbound && !discovery && read.selection.is_empty();
        let hint = match self.next_source_offset {
            Some(_) if !self.other_matches.is_empty() => Some(
                "Send cursor alone to continue the first source. Verify other_matches previews by selected ids with this snapshot, the same window and detail=full.",
            ),
            next if read.limitations.contains(&SourceLimitation::SourcePreview) => {
                Some(if next.is_some() {
                    "Previews only. Use cursor alone for more sources. Verify selected ids with this snapshot, the same window and detail=full."
                } else {
                    "Previews only. Verify selected ids with this snapshot, the same window and detail=full."
                })
            }
            Some(0) => Some("Call recall with cursor alone for the next position."),
            Some(_) => Some("Call recall with cursor alone for more text from this source."),
            None if discovery && read.selection.is_empty() => {
                Some("Try different hints on the same snapshot and window.")
            }
            None if empty_query => Some(
                "Numbers and dates in query are literal. Use window for time filters. Check a proposed value separately from a prior rule.",
            ),
            None => None,
        };
        let verify = if discovery {
            Some(
                "Search hints are clues only. Dates may favor nearby observations. Verify subject, values, event dates and any exceptions in the source. Use query for required terms.",
            )
        } else if partial_only {
            Some("Only partial_match leads. Verify missing conditions separately.")
        } else if !self.other_matches.is_empty() {
            Some("Verify any missing details on partial_match items.")
        } else {
            read.selection.iter().flatten().any(|item| item.partial_match)
                .then_some("Verify missing details on partial_match items. Search separately with this snapshot and the same window.")
        };
        let refine = read.limitations.contains(&SourceLimitation::SelectionLimit)
            .then_some("More matches exist outside this selection. Narrow the query or window with this snapshot.");
        // A caller can relax optional clues in a separate read. Never suggest
        // dropping a resolved subject or reclassify the last page of a mixed
        // selection just because the strict hits were on earlier pages.
        let no_strict = empty_query || (partial_only && !discovery);
        let topic = (no_strict && unbound).then_some(
            "If all terms are optional, try hints alone with distinct words about one subject.",
        );
        let constraints = no_strict.then_some(
            "Keep required terms in query and optional clues in hints. Reuse this snapshot and window. Omit include_partial with hints.",
        );
        let hints = [hint, verify, topic, constraints, refine]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        (!hints.is_empty()).then(|| hints.join(" "))
    }

    /// When a long first hit takes the entire position range, let the caller
    /// inspect the next matches without consuming them or shrinking the hit.
    fn preview_later_matches(&mut self, terms: &PreviewTerms) -> Result<(), MemoryError> {
        let later = self.read.selection.split_off(1);
        let primary = serde_json::json!(public_item(self.read.selection[0].as_ref()))
            .to_string()
            .len();
        // The envelope includes an empty items array. Account for all new
        // fields and guidance as well as escaped source bytes.
        let before = serde_json::json!(self.envelope()).to_string().len();
        let limit = MAX_PAYLOAD
            .saturating_sub(primary)
            .min(before + MAX_PAYLOAD / 4);
        let mut remaining = 0;
        for mut source in later.into_iter().flatten() {
            center_preview(&mut source, terms)?;
            let (excerpt, _) = crate::memory::retrieval::bounded_prefix(
                &source.content,
                RecallDetail::Overview.scalar_limit(),
                MAX_PAYLOAD / 4,
            );
            source.content = excerpt.to_owned();
            if self.other_matches.is_empty() {
                self.other_matches.push(source);
                self.read.limitations.push(SourceLimitation::SourcePreview);
                let size = serde_json::json!(self.envelope()).to_string().len();
                let Some(room) = limit.checked_sub(size) else {
                    self.other_matches.clear();
                    self.read.limitations.pop();
                    break;
                };
                remaining = room;
            } else {
                let size = serde_json::json!(&source).to_string().len() + 1;
                let Some(room) = remaining.checked_sub(size) else {
                    break;
                };
                remaining = room;
                self.other_matches.push(source);
            }
        }
        Ok(())
    }

    pub(crate) fn payload(&self) -> Result<serde_json::Value, MemoryError> {
        let mut result = self.envelope();
        result.items = self
            .read
            .selection
            .iter()
            .map(|item| public_item(item.as_ref()))
            .collect();
        let result = serde_json::json!(result);
        if result.to_string().len() > MAX_PAYLOAD {
            return Err(too_large());
        }
        Ok(result)
    }
}

fn center_preview(
    source: &mut RecalledObservation,
    terms: &PreviewTerms,
) -> Result<(), MemoryError> {
    let offset = terms.offset(&source.content, RecallDetail::Overview.scalar_limit());
    if offset > 0 {
        let byte = source
            .content
            .char_indices()
            .nth(offset)
            .ok_or_else(invalid_cursor)?
            .0;
        source.content.drain(..byte);
        source.preview_offset = Some(offset);
    }
    Ok(())
}

impl RecallPages {
    pub(super) async fn page(
        &self,
        owner: &str,
        mut read: Addressed,
        mut cursor: Cursor,
        subject: Option<SubjectMatch>,
    ) -> Result<SourcePage, MemoryError> {
        let snapshot = cursor.snapshot.clone();
        if cursor.hints.is_some() {
            read.limitations.push(SourceLimitation::SearchHints);
        }
        if cursor.partial_from == Some(0) {
            read.limitations.push(SourceLimitation::PartialMatchesOnly);
        }
        read.selection.drain(..cursor.index);
        let mut next = None;
        if cursor.hints.is_some() && read.selection.len() > HINT_PAGE_SIZE {
            read.selection.truncate(HINT_PAGE_SIZE);
            next = Some((HINT_PAGE_SIZE, 0));
        }
        if cursor.offset > 0 {
            let item = read
                .selection
                .first_mut()
                .and_then(Option::as_mut)
                .ok_or_else(invalid_cursor)?;
            let byte = item
                .content
                .char_indices()
                .nth(cursor.offset)
                .ok_or_else(invalid_cursor)?
                .0;
            item.content.drain(..byte);
        }
        // Hash full evidence before rendering so a changed citation invalidates
        // continuation even when only its prefix fits the requested detail.
        bound_conflicts(&mut read, cursor.detail);
        for evidence in read
            .selection
            .iter_mut()
            .flatten()
            .flat_map(|item| &mut item.evidence)
        {
            let (prefix, _) = crate::memory::retrieval::citation_prefix(
                &evidence.quote,
                cursor.detail.scalar_limit(),
            );
            if prefix.len() < evidence.quote.len() {
                evidence.quote.truncate(prefix.len());
                if !read
                    .limitations
                    .contains(&SourceLimitation::IncompleteCitation)
                {
                    read.limitations.push(SourceLimitation::IncompleteCitation);
                }
            }
        }
        let mut page = SourcePage {
            subject,
            read,
            other_matches: Vec::new(),
            snapshot,
            start_index: cursor.index,
            source_offset: cursor.offset,
            // Reserve the longest handle, offset and guidance before selecting text.
            next_source_offset: Some(usize::MAX),
            cursor: Some("0".repeat(64)),
        };
        let overview = cursor.detail == RecallDetail::Overview;
        // Reserve preview guidance and the limitation before measuring escaped text.
        if overview {
            page.read.limitations.push(SourceLimitation::SourcePreview);
        }
        let preview_terms =
            || PreviewTerms::for_search(cursor.query.as_deref(), cursor.hints.as_deref());
        let terms = overview.then(preview_terms).flatten();
        let mut previewed = false;
        let added = !page.read.limitations.contains(&SourceLimitation::Truncated);
        if added {
            page.read.limitations.push(SourceLimitation::Truncated);
        }
        let mut remaining = MAX_PAYLOAD
            .checked_sub(serde_json::json!(page.envelope()).to_string().len())
            .ok_or_else(too_large)?;
        for (index, item) in page.read.selection.iter_mut().enumerate() {
            if let (Some(terms), Some(source)) = (&terms, item.as_mut()) {
                center_preview(source, terms)?;
            }
            let body = item
                .as_mut()
                .map(|source| std::mem::take(&mut source.content));
            let overhead = serde_json::json!(public_item(item.as_ref()))
                .to_string()
                .len()
                + usize::from(index > 0);
            let room = remaining.saturating_sub(overhead);
            if overhead > remaining {
                if index == 0 {
                    return Err(too_large());
                }
                next = Some((index, 0));
                break;
            }
            if let (Some(source), Some(body)) = (item, body) {
                let (prefix, len) = crate::memory::retrieval::bounded_prefix(
                    &body,
                    cursor.detail.scalar_limit(),
                    room,
                );
                if prefix.len() < body.len() {
                    // A preview ends at the scalar cap. Defer byte-constrained
                    // entries to a fresh page when possible.
                    if index > 0 && (!overview || len < cursor.detail.scalar_limit()) {
                        next = Some((index, 0));
                        break;
                    }
                    if len == 0 {
                        return Err(too_large());
                    }
                    if !overview {
                        source.content = prefix.to_owned();
                        next = Some((0, cursor.offset + len));
                        break;
                    }
                    previewed = true;
                }
                remaining = room - (serde_json::json!(prefix).to_string().len() - 2);
                previewed |= source.preview_offset.is_some();
                let bytes = prefix.len();
                source.content = body;
                source.content.truncate(bytes);
            } else {
                remaining = room;
            }
        }
        page.next_source_offset = next.map(|(_, offset)| offset);
        page.cursor = if let Some((index, offset)) = next {
            if offset > 0
                && cursor.index == 0
                && cursor.offset == 0
                && matches!(cursor.detail, RecallDetail::Standard | RecallDetail::Full)
                && page.read.selection.len() > 1
                && let Some(terms) = preview_terms()
            {
                page.preview_later_matches(&terms)?;
            }
            page.read
                .selection
                .truncate(index + usize::from(offset > 0));
            cursor.index += index;
            cursor.offset = offset;
            Some(self.handles.save(owner, Handle::Cursor(cursor)).await?)
        } else {
            if added {
                page.read.limitations.pop();
            }
            None
        };
        if overview && !previewed {
            page.read
                .limitations
                .retain(|l| *l != SourceLimitation::SourcePreview);
        }
        Ok(page)
    }
}
