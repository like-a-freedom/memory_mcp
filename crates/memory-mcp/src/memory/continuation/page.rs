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

fn item_size(item: Option<&RecalledObservation>) -> usize {
    serde_json::json!(public_item(item)).to_string().len()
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
        if read
            .limitations
            .contains(&SourceLimitation::AmbiguousSubject)
        {
            return Some("Several people or entities share this name. Confirm the intended identity before using any attributes. Use a unique name on the same snapshot and window.".into());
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
                    "preview_offset marks clipped text, even at zero. Use cursor alone for more sources. Verify selected ids with this snapshot, the same window and detail=full."
                } else {
                    "preview_offset marks clipped text, even at zero. Verify selected ids with this snapshot, the same window and detail=full."
                })
            }
            Some(0) => Some("Call recall with cursor alone for the next position."),
            Some(_) => Some("Call recall with cursor alone for more text from this source."),
            None if discovery && read.selection.is_empty() => Some(
                "Try different hints on the same snapshot and window. If you also supplied query and the hints are optional, retry query alone. Keep all required terms and verify each condition.",
            ),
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

    // The primary items are counted separately, including their separators.
    fn envelope_size(&self) -> usize {
        serde_json::json!(self.envelope()).to_string().len()
    }

    fn reserve_cursor(&mut self, offset: usize) {
        // Both opaque handles come from the same fixed-width store.
        self.cursor = Some("0".repeat(self.snapshot.len()));
        self.next_source_offset = Some(offset);
        if !self.read.limitations.contains(&SourceLimitation::Truncated) {
            self.read.limitations.push(SourceLimitation::Truncated);
        }
    }

    /// Price both possible endings using the same metadata as the wire response.
    fn position_headers(&mut self, forced: bool) -> (usize, usize) {
        let terminal = (!forced).then(|| self.envelope_size());
        let count = self.read.limitations.len();
        self.reserve_cursor(0);
        let continued = self.envelope_size();
        self.cursor = None;
        self.next_source_offset = None;
        self.read.limitations.truncate(count);
        (terminal.unwrap_or(continued), continued)
    }

    /// Keep the last complete position that leaves room for a continuation.
    /// Use the larger budget only if the entire remaining selection fits.
    fn fit_positions(
        &mut self,
        detail: RecallDetail,
        terms: Option<&PreviewTerms>,
        forced: bool,
    ) -> Result<Option<(usize, usize)>, MemoryError> {
        let positions = self.read.selection.len();
        if positions == 0 {
            return Ok(None);
        }
        let overview = detail == RecallDetail::Overview;
        let (mut terminal, mut continued) = self.position_headers(forced);
        let mut used = 0;
        let mut with_cursor = 0;
        let mut first_preview = None;
        for index in 0..positions {
            if let Some(source) = &mut self.read.selection[index] {
                if overview {
                    render_preview(source, terms)?;
                } else {
                    let (prefix, _) = crate::memory::retrieval::citation_prefix(
                        &source.content,
                        detail.scalar_limit(),
                    );
                    // Only the first position can split across text pages.
                    if prefix.len() < source.content.len() {
                        break;
                    }
                }
                if first_preview.is_none() && source.preview_offset.is_some() {
                    first_preview = Some(index);
                    self.read.limitations.push(SourceLimitation::SourcePreview);
                    (terminal, continued) = self.position_headers(forced);
                }
            }
            used += item_size(self.read.selection[index].as_ref()) + usize::from(index > 0);
            if used + terminal > MAX_PAYLOAD {
                break;
            }
            if !forced && index + 1 == positions {
                return Ok(None);
            }
            if used + continued <= MAX_PAYLOAD {
                with_cursor = index + 1;
            }
        }

        if with_cursor == 0 {
            // Even the first item has to give up some text for metadata.
            if overview && first_preview.is_none() {
                self.read.limitations.push(SourceLimitation::SourcePreview);
            }
            return self.split_first(detail, forced || positions > 1);
        }
        if first_preview.is_some_and(|index| index >= with_cursor) {
            self.read.limitations.pop();
        }
        self.reserve_cursor(0);
        Ok(Some((with_cursor, 0)))
    }

    fn split_first(
        &mut self,
        detail: RecallDetail,
        later_positions: bool,
    ) -> Result<Option<(usize, usize)>, MemoryError> {
        let overview = detail == RecallDetail::Overview;
        if !overview {
            // A text cursor needs a positive offset and different guidance.
            self.reserve_cursor(usize::MAX);
        } else if later_positions {
            self.reserve_cursor(0);
        }
        let header = self.envelope_size();
        let first = self
            .read
            .selection
            .first_mut()
            .and_then(Option::as_mut)
            .ok_or_else(too_large)?;
        if overview {
            // Metadata can clip even a short prefix. Include its offset
            // before measuring the room left for escaped text.
            first.preview_offset.get_or_insert(0);
        }
        let body = std::mem::take(&mut first.content);
        let room = MAX_PAYLOAD.saturating_sub(header + item_size(Some(first)));
        let (prefix, len) =
            crate::memory::retrieval::bounded_prefix(&body, detail.scalar_limit(), room);
        if len == 0 {
            return Err(too_large());
        }
        first.content = prefix.to_owned();
        if overview {
            Ok(later_positions.then_some((1, 0)))
        } else {
            Ok(Some((0, self.source_offset + len)))
        }
    }

    /// When a long first hit takes the entire position range, let the caller
    /// inspect the next matches without consuming them or shrinking the hit.
    fn preview_later_matches(&mut self, terms: &PreviewTerms) -> Result<(), MemoryError> {
        let later = self.read.selection.split_off(1);
        let primary = item_size(self.read.selection[0].as_ref());
        // The envelope includes an empty items array. Account for all new
        // fields and guidance as well as escaped source bytes.
        let before = self.envelope_size();
        let limit = MAX_PAYLOAD
            .saturating_sub(primary)
            .min(before + MAX_PAYLOAD / 4);
        let mut remaining = 0;
        for mut source in later.into_iter().flatten() {
            render_preview(&mut source, Some(terms))?;
            if self.other_matches.is_empty() {
                self.other_matches.push(source);
                self.read.limitations.push(SourceLimitation::SourcePreview);
                let size = self.envelope_size();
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

/// Presence distinguishes a clipped prefix from a complete note of
/// exactly the same length. Offsets count Unicode scalars, including zero.
fn render_preview(
    source: &mut RecalledObservation,
    terms: Option<&PreviewTerms>,
) -> Result<(), MemoryError> {
    let width = RecallDetail::Overview.scalar_limit();
    let offset = terms.map_or(0, |terms| terms.offset(&source.content, width));
    if offset > 0 {
        let byte = source
            .content
            .char_indices()
            .nth(offset)
            .ok_or_else(invalid_cursor)?
            .0;
        source.content.drain(..byte);
    }
    let (excerpt, _) = crate::memory::retrieval::citation_prefix(&source.content, width);
    if offset > 0 || excerpt.len() < source.content.len() {
        source.preview_offset = Some(offset);
        source.content.truncate(excerpt.len());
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
        page_size: Option<std::num::NonZeroU8>,
    ) -> Result<SourcePage, MemoryError> {
        let snapshot = cursor.snapshot.clone();
        if cursor.hints.is_some() {
            read.limitations.push(SourceLimitation::SearchHints);
        }
        if cursor.partial_from == Some(0) {
            read.limitations.push(SourceLimitation::PartialMatchesOnly);
        }
        read.selection.drain(..cursor.index);
        let limit = match page_size {
            Some(size) => usize::from(size.get()),
            None if cursor.hints.is_some() => HINT_PAGE_SIZE,
            None => read.selection.len(),
        };
        let more = read.selection.len() > limit;
        read.selection.truncate(limit);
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
            next_source_offset: None,
            cursor: None,
        };
        let preview_terms =
            || PreviewTerms::for_search(cursor.query.as_deref(), cursor.hints.as_deref());
        let terms = (cursor.detail == RecallDetail::Overview)
            .then(preview_terms)
            .flatten();
        let next = page.fit_positions(cursor.detail, terms.as_ref(), more)?;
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
            let handle = match page_size {
                Some(size) => Handle::SizedOverview(cursor, size),
                None => Handle::Cursor(cursor),
            };
            Some(self.handles.save(owner, handle).await?)
        } else {
            None
        };
        Ok(page)
    }
}
