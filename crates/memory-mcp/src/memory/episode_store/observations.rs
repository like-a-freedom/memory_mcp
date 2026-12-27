mod hints;
mod query;

use super::{EpisodeStoreClient, valid_public_id, valid_source_id};
use crate::error::MemoryError;
use crate::knowledge::queries::{basis_check, basis_edges};
use crate::logging::recall::RecallStage;
use crate::memory::api::{EvidenceWindow, IdentityEvidence, ObservationCandidate, WindowAxis};
use crate::memory::capabilities::recall::ObservationMatch;
use serde_json::{Value, json};
use std::collections::HashMap;

// Ingestion may precede commit. Migration and processing times cannot
// establish when the server first knew an unversioned observation.
const CREATION: &str = "SELECT VALUE recorded_at FROM knowledge_revision
    WHERE revision = $parent.known_revision AND operation_kind = 'episode_created'
    AND affected_record_ids[0] = $parent.episode_id";

// On SurrealDB 4.1.5 a correlated lookup can materialize the whole inner
// table. Bind scalar keys in named closures so each probe uses its index.
// The lookup and the caller's authorization checks share one snapshot.
fn with_source_lookups(statement: &str) -> String {
    let links = basis_edges("$key");
    let basis = basis_check("$parents");
    format!(
        "SELECT * FROM {{
            LET $source_id = |$key| (SELECT VALUE public_id FROM agent_source_identity
                WHERE episode_id = $key AND withdrawal_revision IS NONE LIMIT 1)[0];
            LET $raw_visible = |$key| array::len((SELECT VALUE revision FROM agent_claim_withdrawal
                WHERE source_episode_id = $key LIMIT 1)) = 0;
            LET $links = |$key| {links};
            LET $readable = |$parents, $allowed_tags| {basis};
            {statement}
        }}"
    )
}

fn observation_candidate(
    row: &Value,
    public_id: &str,
) -> Result<ObservationCandidate, MemoryError> {
    let episode = row
        .as_object()
        .and_then(crate::memory::record_parsing::episode_from_record)
        .ok_or_else(|| MemoryError::Storage("source episode has invalid fields".into()))?;
    let based_on: Vec<String> = serde_json::from_value(row["source_info"]["based_on"].clone())
        .map_err(|_| MemoryError::Storage("invalid observation references".into()))?;
    if based_on
        .iter()
        .any(|id| !valid_source_id(id) && !valid_public_id(id, "claim_"))
    {
        return Err(MemoryError::Storage("invalid observation reference".into()));
    }
    let text = |key: &str| row[key].as_str().map(str::to_owned);
    Ok(ObservationCandidate {
        partial_match: false,
        attribution: crate::memory::api::ObservationAttribution {
            based_on,
            interpretation: text("agent_interpretation"),
            interpretation_status: None,
            declared_origin: text("declared_origin"),
            source_ref: text("external_source_ref"),
        },
        recorded_at: recording(row)?,
        source_id: public_id.to_owned(),
        episode,
    })
}

fn recording(row: &Value) -> Result<Option<chrono::DateTime<chrono::Utc>>, MemoryError> {
    serde_json::from_value(row["recorded_at"].clone())
        .map_err(|_| MemoryError::Storage("invalid observation recording time".into()))
}

/// A read-only binding to the same namespace and revision for IDs, aliases
/// and search. Current policy and withdrawal checks still apply on every call.
pub struct ObservationSnapshot<'a> {
    include_unversioned: bool,
    observation_match: ObservationMatch,
    store: &'a EpisodeStoreClient,
    snapshot: crate::models::ContextSnapshot,
    window: Option<EvidenceWindow>,
}

impl ObservationSnapshot<'_> {
    pub(in crate::memory) fn including_unversioned(mut self, enabled: bool) -> Self {
        self.include_unversioned = enabled;
        self
    }

    pub(in crate::memory) fn read_revision(&self) -> crate::knowledge::api::ReadRevision {
        crate::knowledge::api::ReadRevision {
            number: self.snapshot.known_revision,
            include_unversioned: self.include_unversioned,
        }
    }

    pub(in crate::memory) async fn addressed_observations(
        &self,
        ids: &[String],
        tags: &[String],
    ) -> Result<HashMap<String, ObservationCandidate>, MemoryError> {
        self.store
            .select_visible_observations(ids, tags, Some(self), None)
            .await?
            .into_iter()
            .map(|(id, row)| {
                let candidate = observation_candidate(&row, &id)?;
                Ok((id, candidate))
            })
            .collect()
    }

    pub(in crate::memory) async fn assertion_basis(
        &self,
        assertion: &crate::memory::episode_context_store::Assertion,
        tags: &[String],
    ) -> Result<Option<ObservationCandidate>, MemoryError> {
        self.store
            .select_visible_observation(&assertion.source, tags, Some(self), Some(assertion))
            .await?
            .map(|record| observation_candidate(&record, &assertion.source))
            .transpose()
    }

    pub(in crate::memory) async fn visible_assertions(
        &self,
        lookup: crate::memory::episode_context_store::AssertionLookup,
        ids: &[&str],
        tags: &[String],
    ) -> Result<Vec<crate::memory::episode_context_store::Assertion>, MemoryError> {
        RecallStage::Assertions
            .measure(crate::memory::episode_context_store::visible_assertions(
                lookup,
                &self.store.db,
                ids,
                tags,
                self,
            ))
            .await
    }

    pub(in crate::memory) async fn conflicts(
        &self,
        ids: Vec<&str>,
        tags: &[String],
    ) -> Result<(Vec<[crate::memory::api::ConflictQuote; 2]>, bool), MemoryError> {
        let Some(reader) = self.store.relations.as_deref().filter(|_| !ids.is_empty()) else {
            return Ok((vec![], false));
        };
        let mut vars = json!({"ids":ids,"allowed_tags":tags,"cutoff":self.snapshot.valid_at});
        let filter = temporal_filter(Some(self), &mut vars);
        RecallStage::Conflicts
            .measure(crate::memory::episode_context_store::source_conflicts(
                &self.store.db,
                reader,
                self,
                tags,
                vars,
                &filter,
            ))
            .await
    }

    pub fn with_window(
        mut self,
        axis: Option<WindowAxis>,
        from: Option<&str>,
        before: Option<&str>,
        query: &str,
    ) -> Result<Self, MemoryError> {
        self.window = Some(EvidenceWindow::resolve(axis, from, before, query)?);
        Ok(self)
    }

    pub(in crate::memory) fn with_observation_match(mut self, policy: ObservationMatch) -> Self {
        self.observation_match = policy;
        self
    }

    pub(in crate::memory) fn using_window(mut self, window: Option<EvidenceWindow>) -> Self {
        self.window = window;
        self
    }

    pub fn window(&self) -> Option<EvidenceWindow> {
        self.window
    }

    pub fn boundary(&self) -> &crate::models::ContextSnapshot {
        &self.snapshot
    }
}

impl EpisodeStoreClient {
    pub async fn observation_snapshot(
        &self,
        temporal: crate::models::TemporalContextQuery,
    ) -> Result<ObservationSnapshot<'_>, MemoryError> {
        let knowledge = crate::knowledge::KnowledgeStoreClient::from_bound(self.db.clone());
        let snapshot = RecallStage::Snapshot
            .measure(crate::memory::api::resolve_snapshot(&knowledge, temporal))
            .await?;
        Ok(self.pinned_observations(snapshot))
    }

    pub(in crate::memory) fn pinned_observations(
        &self,
        snapshot: crate::models::ContextSnapshot,
    ) -> ObservationSnapshot<'_> {
        ObservationSnapshot {
            store: self,
            include_unversioned: false,
            observation_match: ObservationMatch::OnMiss,
            window: None,
            snapshot,
        }
    }
}

trait ObservationScope: Send + Sync {
    fn store(&self) -> &EpisodeStoreClient;
    fn pinned(&self) -> Option<&ObservationSnapshot<'_>>;
}
impl ObservationScope for EpisodeStoreClient {
    fn store(&self) -> &EpisodeStoreClient {
        self
    }
    fn pinned(&self) -> Option<&ObservationSnapshot<'_>> {
        None
    }
}
impl ObservationScope for ObservationSnapshot<'_> {
    fn store(&self) -> &EpisodeStoreClient {
        self.store
    }
    fn pinned(&self) -> Option<&ObservationSnapshot<'_>> {
        Some(self)
    }
}

// A single dated occurrence can qualify a whole raw source. Never combine
// a query hit in one statement with a date in another. Day precision requires
// the complete UTC day to fit inside the requested interval.
const OCCURRENCE_DAY: &str = r"{
    LET $text = string::lowercase(string::trim(content));
    IF !string::matches($text, /^[a-zа-яё0-9 _-]+ (occurred on|happened on|произошло|произошла|произошел|произошёл) [0-9]{4}-[0-9]{2}-[0-9]{2}[.]?$/)
        OR string::matches($text, /(^| )(not|never|no|if|не|если)( |$)/) { RETURN false; };
    LET $day = string::split(string::split($text, '.')[0], ' ').last();
    IF !string::is_datetime($day) { RETURN false; };
    LET $start = type::datetime($day);
    RETURN ($window_from IS NULL OR $start >= type::datetime($window_from))
        AND ($window_before IS NULL OR $start + 1d <= type::datetime($window_before));
}";

fn temporal_filter(snapshot: Option<&ObservationSnapshot<'_>>, vars: &mut Value) -> String {
    let Some(view) = snapshot else {
        return "true".into();
    };
    vars["valid_at"] = json!(view.snapshot.valid_at);
    vars["known_revision"] = json!(view.snapshot.known_revision);
    vars["include_unversioned"] = json!(view.include_unversioned);
    let mut filter = crate::memory::queries::AT_REVISION.to_owned();
    let Some(window) = view.window else {
        return filter;
    };
    let instant = match window.axis {
        None => return filter,
        Some(WindowAxis::Event) => {
            vars["window_from"] = json!(window.from);
            vars["window_before"] = json!(window.before);
            return format!("{filter} AND {OCCURRENCE_DAY}");
        }
        Some(WindowAxis::Observation) => {
            filter.push_str(" AND t_ref IS NOT NONE AND t_ref IS NOT NULL");
            "t_ref"
        }
        Some(WindowAxis::Recording) => {
            // Apply both bounds in one lookup of the creation revision.
            filter.push_str(&format!(" AND array::len(({CREATION}"));
            "recorded_at"
        }
    };
    if let Some(from) = window.from {
        vars["window_from"] = json!(from);
        filter.push_str(&format!(" AND {instant} >= type::datetime($window_from)"));
    }
    if let Some(before) = window.before {
        vars["window_before"] = json!(before);
        filter.push_str(&format!(" AND {instant} < type::datetime($window_before)"));
    }
    if window.axis == Some(WindowAxis::Recording) {
        filter.push_str(" LIMIT 1)) = 1");
    }
    filter
}

#[async_trait::async_trait]
impl<T: ObservationScope> crate::memory::api::ObservationReader for T {
    async fn read_observation(
        &self,
        allowed_tags: &[String],
        public_id: &str,
    ) -> Result<Option<ObservationCandidate>, MemoryError> {
        let Some(record) = self
            .store()
            .select_visible_observation(public_id, allowed_tags, self.pinned(), None)
            .await?
        else {
            return Ok(None);
        };
        observation_candidate(&record, public_id).map(Some)
    }
}

#[async_trait::async_trait]
impl<T: ObservationScope> crate::memory::api::ObservationSearch for T {
    async fn lookup_identities(
        &self,
        keys: &[&str],
        allowed_tags: &[String],
    ) -> Result<Vec<IdentityEvidence>, MemoryError> {
        let mut vars = json!({"keys": keys, "allowed_tags":allowed_tags});
        let filter = temporal_filter(self.pinned(), &mut vars);
        // The schema stores an optional string array. Match its elements
        // explicitly so the index can skip every source without a name.
        let statement = with_source_lookups(&format!(
            "SELECT * FROM (SELECT name_origin, identity_name AS name, identity_aliases AS aliases,
                $source_id(episode_id) AS source_id FROM episode
                WHERE identity_keys.* CONTAINSANY $keys AND $raw_visible(episode_id) AND {filter}
                AND (policy_tags IS NONE OR policy_tags IS NULL OR policy_tags = [] OR policy_tags CONTAINSANY $allowed_tags))
             WHERE source_id IS NOT NONE AND $readable($links(source_id), $allowed_tags)
             ORDER BY source_id"
        ));
        let rows = RecallStage::IdentityLookup
            .measure(self.store().db.query(&statement, Some(vars)))
            .await?;
        let bindings: Vec<IdentityEvidence> = serde_json::from_value(rows)
            .map_err(|_| MemoryError::Storage("invalid identity evidence".into()))?;
        if bindings
            .iter()
            .any(|binding| !valid_source_id(&binding.source_id))
        {
            return Err(MemoryError::Storage(
                "invalid identity evidence source".into(),
            ));
        }
        Ok(bindings)
    }

    async fn search_observations(
        &self,
        query: &str,
        allowed_tags: &[String],
        binding: Option<&IdentityEvidence>,
        literal: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ObservationCandidate>, MemoryError> {
        self.store()
            .search_agent_observations(
                query,
                allowed_tags,
                binding,
                literal,
                SearchPage { limit, seen: &[] },
                self.pinned(),
            )
            .await
    }

    async fn refill_named_observations(
        &self,
        query: &str,
        allowed_tags: &[String],
        binding: &IdentityEvidence,
        literal: Option<&str>,
        limit: usize,
        seen: &[String],
    ) -> Result<Vec<ObservationCandidate>, MemoryError> {
        self.store()
            .search_agent_observations(
                query,
                allowed_tags,
                Some(binding),
                literal,
                SearchPage { limit, seen },
                self.pinned(),
            )
            .await
    }
}

struct SearchPage<'a> {
    limit: usize,
    seen: &'a [String],
}

impl EpisodeStoreClient {
    /// Resolve a source identity within the bound namespace. The returned
    /// record is internal; callers must apply current visibility policy before
    /// disclosing any source data.
    pub async fn select_agent_observation(
        &self,
        public_id: &str,
    ) -> Result<Option<Value>, MemoryError> {
        self.select_visible_observation(public_id, &[], None, None)
            .await
    }

    async fn select_visible_observation(
        &self,
        public_id: &str,
        allowed_tags: &[String],
        snapshot: Option<&ObservationSnapshot<'_>>,
        assertion: Option<&crate::memory::episode_context_store::Assertion>,
    ) -> Result<Option<Value>, MemoryError> {
        let mut rows = self
            .select_visible_observations(&[public_id], allowed_tags, snapshot, assertion)
            .await?;
        Ok(rows.remove(public_id))
    }

    /// Resolve the bounded public IDs first. Only validated episode keys
    /// participate in the second read, regardless of the identity row order.
    async fn select_visible_observations(
        &self,
        ids: &[impl AsRef<str>],
        allowed_tags: &[String],
        snapshot: Option<&ObservationSnapshot<'_>>,
        assertion: Option<&crate::memory::episode_context_store::Assertion>,
    ) -> Result<HashMap<String, Value>, MemoryError> {
        let ids = ids
            .iter()
            .map(AsRef::as_ref)
            .filter(|id| valid_source_id(id))
            .collect::<Vec<_>>();
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        // Check all parents before returning citations in stable order.
        let statement = with_source_lookups(
            "SELECT public_id, episode_id, array::sort(parents) AS based_on, raw_visible
             FROM (SELECT public_id, episode_id, $links(public_id) AS parents,
                    $raw_visible(episode_id) AS raw_visible FROM agent_source_identity
                    WHERE withdrawal_revision IS NONE AND public_id IN $ids)
             WHERE $readable(parents, $allowed_tags)",
        );
        let rows = RecallStage::AddressedSources
            .measure(self.db.query_rows(
                &statement,
                Some(json!({"ids": ids, "allowed_tags":allowed_tags})),
            ))
            .await?;
        let mut mappings = HashMap::with_capacity(rows.len());
        for mut row in rows {
            let Some(Value::String(public_id)) =
                row.as_object_mut().and_then(|r| r.remove("public_id"))
            else {
                return Err(MemoryError::Storage("missing observation identity".into()));
            };
            if !ids.contains(&public_id.as_str()) {
                return Err(MemoryError::Storage(
                    "unexpected observation identity".into(),
                ));
            }
            // Only a Knowledge-authorized, independent verbatim claim may
            // survive partial withdrawal. Never expose the mixed source.
            let quote = if row["raw_visible"] == true {
                None
            } else if let Some(a) = assertion.filter(|a| {
                a.source == public_id && a.quote == a.content && !a.quote.trim().is_empty()
            }) {
                Some(a.quote.as_str())
            } else {
                continue;
            };
            let record_id = row["episode_id"].as_str().ok_or_else(|| {
                MemoryError::Storage("source identity has invalid episode mapping".into())
            })?;
            crate::storage::require_record_kind(record_id, "episode")?;
            let key = record_id
                .strip_prefix("episode:")
                .ok_or_else(|| MemoryError::Storage("invalid episode mapping".into()))?;
            if mappings
                .insert(key.to_owned(), (public_id, row, quote))
                .is_some()
            {
                return Err(MemoryError::Storage("duplicate episode identity".into()));
            }
        }
        if mappings.is_empty() {
            return Ok(HashMap::new());
        }
        let mut vars = json!({"keys":mappings.keys().collect::<Vec<_>>()});
        let filter = temporal_filter(snapshot, &mut vars);
        let selection =
            format!("FROM array::map($keys, |$key| type::record('episode',$key)) WHERE {filter}");
        let projection = "SELECT *, record::id(id) AS record_key";
        let statement = if mappings.len() == 1 {
            // A single ledger seek avoids constructing a page lookup for
            // a direct read or a claim's individual quotation.
            format!("{projection}, ({CREATION} LIMIT 1)[0] AS recorded_at {selection}")
        } else {
            let rows = with_creation_times(&format!("{projection} {selection}"));
            format!("RETURN {{ {rows} }}")
        };
        let rows = RecallStage::SourceContent
            .measure(self.db.query_rows(&statement, Some(vars)))
            .await?;
        let mut sources = HashMap::with_capacity(rows.len());
        for mut source in rows {
            let (id, info, quote) = source
                .as_object_mut()
                .and_then(|row| row.remove("record_key"))
                .and_then(|key| mappings.remove(key.as_str()?))
                .ok_or_else(|| MemoryError::Storage("unexpected episode key".into()))?;
            if source["episode_id"] != info["episode_id"] {
                return Err(MemoryError::Storage("episode identity mismatch".into()));
            }
            if let Some(quote) = quote {
                if !source["content"]
                    .as_str()
                    .is_some_and(|body| body.lines().any(|line| line == quote))
                {
                    continue;
                }
                source["content"] = json!(quote);
                source["source_info"] = json!({"based_on":[]});
                for key in [
                    "agent_interpretation",
                    "declared_origin",
                    "external_source_ref",
                ] {
                    source[key] = Value::Null;
                }
            } else {
                source["source_info"] = info;
            }
            sources.insert(id, source);
        }
        if snapshot.is_none() && !mappings.is_empty() {
            return Err(MemoryError::Storage(
                "source identity points to a missing episode".into(),
            ));
        }
        Ok(sources)
    }

    // Keep collection, authorization and ranking inside one server deadline.
    // Leave headroom for error delivery before the transport deadline.
    async fn ranked_rows(
        &self,
        stage: RecallStage,
        statement: &str,
        vars: Value,
    ) -> Result<Vec<Value>, MemoryError> {
        // Keep the basis walk outside nested matching projections. A local
        // predicate shares the query snapshot and SurrealDB's parser budget.
        let bounded = format!("{} TIMEOUT 20s", with_source_lookups(statement));
        match stage
            .measure(self.db.query_once(&bounded, Some(vars)))
            .await?
        {
            Value::Array(rows) => Ok(rows),
            _ => Err(MemoryError::Storage(
                "source search returned invalid rows".into(),
            )),
        }
    }

    /// Internal lexical lookup under current source and dependency visibility.
    /// The caller still enforces the operation grant.
    async fn search_agent_observations(
        &self,
        query: &str,
        allowed_tags: &[String],
        binding: Option<&IdentityEvidence>,
        literal: Option<&str>,
        page: SearchPage<'_>,
        snapshot: Option<&ObservationSnapshot<'_>>,
    ) -> Result<Vec<ObservationCandidate>, MemoryError> {
        let SearchPage { limit, seen } = page;
        // A shared match is one source, not two independent pieces of evidence.
        let mut vars = json!({
            "allowed_tags": allowed_tags,
            "unbound": binding.is_none(), "origin": binding.and_then(|b| b.name_origin.as_deref())
        });
        let mut filter = temporal_filter(snapshot, &mut vars);
        if !seen.is_empty() {
            vars["seen_episodes"] = json!(seen);
            filter.push_str(" AND episode_id NOT IN $seen_episodes");
        }
        // An explicit identity keeps both of its spellings and takes priority
        // over a morphological alternative. Each leg retains its own codes.
        let surface = if binding.is_none() && literal.is_none() {
            crate::shared::search::russian_noun_surface(query)
        } else {
            None
        };
        let alternate = literal.or_else(|| surface.as_ref().map(|probe| probe.query.as_str()));
        let whole_word = surface
            .as_ref()
            .and_then(|probe| probe.whole_word.as_deref());
        let mut predicate = query::predicate(&mut vars, query, alternate, whole_word, None);
        // Corpus-wide FTS scores change with later or inaccessible inserts.
        // A pinned search uses only the source itself and its revision.
        let focused = snapshot.is_some() && query.split_whitespace().nth(1).is_some();
        let (score, strict_order) = if focused {
            ("focused", SourceOrder::Focused)
        } else if snapshot.is_some() {
            ("known_revision", SourceOrder::Score)
        } else if alternate.is_some() {
            (
                "math::max([search::score(1) ?? 0, search::score(2) ?? 0])",
                SourceOrder::Score,
            )
        } else {
            ("search::score(1)", SourceOrder::Score)
        };
        // Rank small references first. Only the bounded page needs full
        // episode content and creation timestamps. A dependency is not a vote.
        let eligible = |predicate: &str| {
            format!(
            "episode WHERE {predicate} AND $raw_visible(episode_id) AND {filter}
             AND ($unbound OR (name_origin ?? NULL) = $origin)
             AND (policy_tags IS NONE OR policy_tags IS NULL OR policy_tags = [] OR policy_tags CONTAINSANY $allowed_tags)"
        )
        };
        // SurrealDB 4.1.5's BoundSortTopK requires a literal LIMIT. Render
        // only the server's usize here. All caller text stays bound.
        let select =
            |fields: &str, (terms, from): (&str, String), order: SourceOrder, take: usize| {
                let pool = authorized_pool(fields, &from, order, take);
                let rows = hydrate("$pool");
                format!("{terms} {pool} {rows}")
            };
        let policy = snapshot.map_or(&ObservationMatch::OnMiss, |view| &view.observation_match);
        if let ObservationMatch::Hints(extra) = policy {
            let mut hint_vars = vars.clone();
            hint_vars["limit"] = json!(limit);
            let search = match (extra, binding) {
                (Some(terms), _) => hints::Search::Required {
                    predicate: &predicate,
                    terms,
                },
                (None, Some(identity)) => hints::Search::Named {
                    text: query,
                    identity,
                    literal,
                },
                (None, None) => hints::Search::Topic(query),
            };
            if let Some(statement) = hints::statement(&mut hint_vars, search, eligible) {
                let rows = self
                    .ranked_rows(RecallStage::HintSearch, &statement, hint_vars)
                    .await?;
                // The analyzer can request the strict fallback. An empty
                // list is a completed search and must not broaden the read.
                if !matches!(rows.as_slice(), [Value::Null]) {
                    return candidates(&rows, 0);
                }
            }
            // With insufficient independent clues or an explicit exclusion
            // require all terms, including any separately supplied constraint.
            if let Some(terms) = extra {
                predicate.push_str(" AND ");
                predicate.push_str(&query::strict_hints(&mut vars, terms));
            }
        }
        let from = eligible(&predicate);
        let candidates_from = if focused {
            query::focused_candidates(&from)
        } else {
            ("", from)
        };
        let strict = select(
            &format!("id, episode_id, known_revision, {score} AS score, false AS lead_only"),
            candidates_from,
            strict_order,
            limit,
        );
        let mut rows = self
            .ranked_rows(RecallStage::StrictSearch, &strict, vars.clone())
            .await?;
        if matches!(policy, ObservationMatch::Hints(_)) {
            return candidates(&rows, 0);
        }
        let strict_count = rows.len();
        // A nonempty strict selection always owns the first positions. Only
        // inspect visible matches when deciding whether to supplement it.
        let supplement = !rows.is_empty() && *policy == ObservationMatch::Automatic;
        if rows.len() < limit
            && (rows.is_empty() || *policy != ObservationMatch::OnMiss)
            && let Some(description) = query::descriptive_query(query, binding, literal)
            && (!supplement || query::scattered(&rows, query, alternate))
        {
            let mut predicate =
                query::predicate(&mut vars, query, literal, None, Some(&description));
            let room = limit - rows.len();
            if !rows.is_empty() {
                vars["excluded"] =
                    Value::Array(rows.iter().map(|row| row["episode_id"].clone()).collect());
                predicate.push_str(" AND episode_id NOT IN $excluded");
            }
            vars["terms"] = json!(description.terms.join(" "));
            vars["topic"] = json!(description.topic);
            vars["alias"] = json!(description.alias);
            vars["allow_leads"] = json!(rows.is_empty());
            // Ties favor a topic in the opening, then a shorter note.
            let (terms, candidates) =
                query::descriptive_candidates(&mut vars, &description.terms, predicate, eligible);
            let partial = select(
                "id, episode_id, score, focused, size, lead_only",
                (&terms, candidates),
                SourceOrder::Partial,
                if supplement {
                    room.min(query::SUPPLEMENT_LIMIT)
                } else {
                    room
                },
            );
            let mut more = self
                .ranked_rows(RecallStage::PartialSearch, &partial, vars)
                .await?;
            // A weak lead never displaces a regular result, even a derived
            // one. Decide only after source and dependency checks and LIMIT.
            let leads_only = more.first().is_some_and(|row| row["lead_only"] == true);
            if !leads_only {
                more.retain(|row| row["lead_only"] != true);
            }
            if supplement || leads_only {
                query::bound_supplement(&mut more)?;
            }
            rows.append(&mut more);
        }
        candidates(&rows, strict_count)
    }
}

enum SourceOrder {
    Score,
    Focused,
    Partial,
    Hints,
}

impl SourceOrder {
    // All orders use the public ranking's leading flags, descending
    // relevance, and a deterministic ascending tie-break. Swap operands
    // for the descending keys when seeking the next tuple. This retains
    // the last candidate instead of every ID skipped by the search.
    fn order_and_boundary(self, derived: &str) -> (String, String) {
        let (descending, ascending): (&[&str], &[&str]) = match self {
            Self::Score => (&["score"], &["episode_id"]),
            Self::Focused => (&["score", "known_revision"], &["episode_id"]),
            Self::Partial => (&["score", "focused"], &["size", "episode_id"]),
            Self::Hints => (&["support", "known_revision"], &["episode_id"]),
        };
        let order = format!(
            "{} DESC, {} ASC",
            descending.join(" DESC, "),
            ascending.join(" ASC, ")
        );
        let after = format!(
            "[lead_only, {derived}, $after.{}, {}] > [$after.lead_only, $after.derived, {}, $after.{}]",
            descending.join(", $after."),
            ascending.join(", "),
            descending.join(", "),
            ascending.join(", $after."),
        );
        (order, after)
    }
}

// A link changes a source's rank. Its ancestors determine visibility.
// A page of direct, non-lead sources already in this order is final.
// Otherwise rank the full match set unless the probe exhausted it.
// Never let an unreadable winner displace a readable source or enter
// corpus statistics. A rejected candidate must have at least one edge,
// so the edge count bounds how many more batches can be needed.
// Integer division counts further batches after the first page, including
// a partial last batch. Traverse the bound in square blocks. One range
// for all edges can exhaust the engine limit even on a tiny search.
fn authorized_pool(fields: &str, from: &str, order: SourceOrder, take: usize) -> String {
    let derived = "$derived(public_id)";
    let (order, after) = order.order_and_boundary(derived);
    // Probe up to one extra page of compact references, capped at 64
    // extras for large hint pools. A few summaries need not trigger the
    // full sort. Only the probe is capped, never the eligible set.
    let batch = take.saturating_add(take.min(64));
    let last = take.saturating_sub(1);
    let rank = format!("ORDER BY lead_only ASC, derived ASC, {order}");
    let classify = |columns: &str, input: &str| {
        format!(
            "SELECT *, {derived} AS derived
             FROM (SELECT {columns}, $source_id(episode_id) AS public_id FROM {input})
             WHERE public_id IS NOT NONE"
        )
    };
    let prefix = classify("*", "$probe");
    let full = classify(fields, from);
    // Resolve shared single parents once per batch in the same snapshot.
    // A synthesis must still satisfy the joint depth and breadth checks.
    format!(
        "LET $derived = |$id| array::len((SELECT VALUE id FROM agent_source_dependency
            WHERE source_id = $id LIMIT 1)) > 0;
         LET $probe = SELECT {fields} FROM {from} ORDER BY lead_only ASC, {order} LIMIT {batch};
         LET $first = {prefix} {rank};
         LET $scan = |$after| {{ {full} AND ($after IS NONE OR {after}) {rank} LIMIT {batch} }};
         LET $page = IF array::len($probe) < {batch} OR
             ($first[{last}].lead_only = false AND $first[{last}].derived = false) {{
            $first
         }} ELSE {{
            $scan(NONE)
         }};
         LET $visible = |$candidates| {{
            IF !array::any($candidates.derived) {{ RETURN $candidates; }};
            LET $bound = SELECT *, $links(public_id) AS parents FROM $candidates;
            LET $single = array::distinct(SELECT VALUE parents[0] FROM $bound WHERE array::len(parents) = 1);
            LET $allowed = array::filter($single, |$source| $readable([$source], $allowed_tags));
            RETURN (SELECT * FROM $bound WHERE !derived OR IF array::len(parents) = 1 {{
                parents[0] IN $allowed
            }} ELSE {{
                $readable(parents, $allowed_tags)
            }});
         }};
         LET $verified = array::slice($visible($page),0,{take});
         LET $ranked = IF array::len($page) = {batch} AND array::len($verified) < {take} {{
            LET $edges = (SELECT VALUE count() FROM agent_source_dependency GROUP ALL)[0];
            LET $rounds = ($edges + {take} - 1) / {batch};
            LET $width = <int>math::ceil(math::sqrt($rounds));
            LET $block = array::range(0,$width);
            LET $refill = |$state,$step| {{
                IF $state.last IS NONE {{ RETURN $state; }};
                LET $next = $scan($state.last);
                LET $fresh = $visible($next);
                LET $kept = array::slice(array::concat($state.kept, $fresh),0,{take});
                IF array::len($next) < {batch} OR array::len($kept) = {take} {{
                    RETURN {{kept:$kept}};
                }};
                RETURN {{last:array::last($next), kept:$kept}};
            }};
            LET $result = array::fold($block, {{last:array::last($page), kept:$verified}}, |$state,$step| {{
                IF $state.last IS NONE {{ RETURN $state; }};
                RETURN array::fold($block, $state, $refill);
            }});
            $result.kept
         }} ELSE {{ $verified }};
         LET $pool = SELECT *, {{public_id:public_id, based_on:array::sort(parents ?? [])}} AS source_info
            FROM $ranked;"
    )
}

fn hydrate(ranked: &str) -> String {
    with_creation_times(&format!(
        "SELECT VALUE (SELECT *, $parent.source_info AS source_info, $parent.score AS match_score,
            $parent.lead_only AS lead_only,
            record::id(id) AS record_key FROM ONLY $parent.id)
         FROM ({ranked})"
    ))
}

// Resolve creation times for just the selected page. A stored revision
// alone is insufficient proof that the ledger entry belongs to this row.
fn with_creation_times(episodes: &str) -> String {
    format!(
        "LET $selected = {episodes};
         IF array::len($selected) = 0 {{ RETURN []; }};
         LET $revisions = $selected.known_revision;
         LET $created = object::from_entries(SELECT VALUE [<string>revision,
            {{episode:affected_record_ids[0],at:recorded_at}}]
            FROM knowledge_revision WHERE revision IN $revisions
            AND operation_kind = 'episode_created');
         RETURN (SELECT *, IF known_revision IS NOT NONE AND
            $created[<string>known_revision].episode = episode_id {{
                $created[<string>known_revision].at
            }} AS recorded_at FROM $selected);"
    )
}

fn candidates(
    rows: &[Value],
    strict_count: usize,
) -> Result<Vec<ObservationCandidate>, MemoryError> {
    let mut results = Vec::with_capacity(rows.len());
    for row in rows {
        let key = row["record_key"]
            .as_str()
            .ok_or_else(|| MemoryError::Storage("unsupported episode key".into()))?;
        if row["episode_id"] != format!("episode:{key}") {
            return Err(MemoryError::Storage("episode identity mismatch".into()));
        }
        let public_id = row["source_info"]["public_id"]
            .as_str()
            .filter(|id| valid_source_id(id))
            .ok_or_else(|| MemoryError::Storage("source episode has no identity mapping".into()))?;
        let mut candidate = observation_candidate(row, public_id)?;
        candidate.partial_match = results.len() >= strict_count;
        results.push(candidate);
    }
    Ok(results)
}
