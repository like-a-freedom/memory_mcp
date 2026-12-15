use super::{EpisodeStoreClient, RAW_VISIBLE, valid_public_id, valid_source_id};
use crate::error::MemoryError;
use crate::knowledge::queries::BASIS_VISIBLE;
use crate::memory::api::{EvidenceWindow, IdentityEvidence, ObservationCandidate, WindowAxis};
use serde_json::{Value, json};

// Ingestion may precede commit. Migration and processing times cannot
// establish when the server first knew an unversioned observation.
const CREATION: &str = "SELECT VALUE recorded_at FROM knowledge_revision
    WHERE revision = $parent.known_revision AND operation_kind = 'episode_created'
    AND affected_record_ids[0] = $parent.episode_id";

// Only project public IDs after the dependency visibility check.
const SOURCE_LINKS: &str = "(SELECT VALUE target_source_id FROM agent_source_dependency
    WHERE source_id = $parent.public_id ORDER BY target_source_id)";

// BM25 term-frequency saturation with a fixed 100-token reference length
// (k1 = 1.2, b = 0.75). No corpus statistics: later writes or invisible
// records must not change a pinned search. Count each query stem once.
const LOCAL_RELEVANCE: &str = "{
    LET $tokens = search::analyze('memory_fts', content);
    LET $penalty = 0.3 + 0.009 * array::len($tokens);
    RETURN math::sum(array::map(array::distinct(search::analyze('memory_fts', $query)), |$stem| {
        LET $count = array::len(array::filter_index($tokens, $stem));
        RETURN $count / ($count + $penalty);
    }));
}";

/// The class tokenizer indexes an ASCII hyphen as a required punctuation
/// term. Split word compounds for FTS only, after literal identity resolution.
/// Preserve signs, numeric ranges and punctuation outside word boundaries.
fn observation_fts_query(query: &str) -> std::borrow::Cow<'_, str> {
    let mut normalized = std::borrow::Cow::Borrowed(query);
    for (offset, _) in query.match_indices('-') {
        if query[..offset].ends_with(char::is_alphabetic)
            && query[offset + 1..].starts_with(char::is_alphabetic)
        {
            normalized.to_mut().replace_range(offset..=offset, " ");
        }
    }
    normalized
}

struct DescriptiveQuery {
    topic: String,
    alias: Option<String>,
    terms: Vec<String>,
}

impl DescriptiveQuery {
    const MAX_TERMS: usize = 8;

    // Every eligible record contains the topic and at least one descriptor.
    // Bind whole conjunctions so the FTS index can intersect their postings.
    // For longer inputs keep the topic scan rather than truncate the query.
    fn predicate(&self, vars: &mut Value, original: &str) -> String {
        if self.terms.len() > Self::MAX_TERMS {
            vars["query"] = json!(self.topic);
            vars["literal"] = json!(self.alias);
            return original.to_owned();
        }
        let mut clauses = Vec::new();
        for topic in std::iter::once(&self.topic).chain(&self.alias) {
            for term in &self.terms {
                let index = clauses.len() + 1;
                vars[format!("match{index}")] = json!(format!("{topic} {term}"));
                clauses.push(format!("content @{index}@ $match{index}"));
            }
        }
        format!("({})", clauses.join(" OR "))
    }
}

/// Keep the resolved leading name (including a multi-word alias) intact.
/// For unbound searches the first word is the required topic. Never relax
/// reference-like inputs, explicit numbers, quoted text or negation.
fn descriptive_query(
    query: &str,
    binding: Option<&IdentityEvidence>,
    literal: Option<&str>,
) -> Option<DescriptiveQuery> {
    use crate::knowledge::entity_resolution::normalize_entity_name;
    use crate::shared::search::{search_surface_terms, unique_query_terms};

    let query = query.trim();
    let topic = match binding {
        Some(identity) => normalize_entity_name(&identity.name),
        None => query.split_whitespace().next()?.to_owned(),
    };
    let suffix = query.strip_prefix(&topic)?;
    let alias = match literal {
        Some(text) => Some(text.strip_suffix(suffix)?.trim()),
        None => None,
    };
    let mut required = search_surface_terms(&topic);
    if required.is_empty() || alias == Some("") {
        return None;
    }
    if let Some(name) = alias {
        required.extend(search_surface_terms(name));
    }
    let text = observation_fts_query(suffix.trim_end_matches(['?', '!', '.'])).to_lowercase();
    if !text.chars().all(|c| c.is_alphabetic() || c.is_whitespace())
        || text.split_whitespace().any(|word| {
            matches!(
                word,
                "no" | "not"
                    | "never"
                    | "without"
                    | "except"
                    | "не"
                    | "нет"
                    | "без"
                    | "кроме"
                    | "никогда"
            )
        })
    {
        return None;
    }
    let mut terms = unique_query_terms(&search_surface_terms(&text));
    terms.retain(|term| !required.contains(term));
    if terms.len() < 3 {
        return None;
    }
    Some(DescriptiveQuery {
        topic: observation_fts_query(&topic).into_owned(),
        alias: alias.map(|s| observation_fts_query(s).into_owned()),
        terms,
    })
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
    include_partial: bool,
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
        crate::memory::episode_context_store::visible_assertions(
            lookup,
            &self.store.db,
            ids,
            tags,
            self,
        )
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
        crate::memory::episode_context_store::source_conflicts(
            &self.store.db,
            reader,
            self,
            tags,
            vars,
            &filter,
        )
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

    pub(in crate::memory) fn including_partial_matches(mut self, enabled: bool) -> Self {
        self.include_partial = enabled;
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
        let snapshot = crate::memory::api::resolve_snapshot(&knowledge, temporal).await?;
        Ok(self.pinned_observations(snapshot))
    }

    pub(in crate::memory) fn pinned_observations(
        &self,
        snapshot: crate::models::ContextSnapshot,
    ) -> ObservationSnapshot<'_> {
        ObservationSnapshot {
            store: self,
            include_unversioned: false,
            include_partial: false,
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
        let basis = BASIS_VISIBLE.as_str();
        let mut vars = json!({"keys": keys, "allowed_tags":allowed_tags});
        let filter = temporal_filter(self.pinned(), &mut vars);
        let rows = self.store().db.query(
            &format!("SELECT name_origin, identity_name AS name, identity_aliases AS aliases, (SELECT VALUE public_id FROM agent_source_identity WHERE episode_id = $parent.episode_id AND withdrawal_revision IS NONE LIMIT 1)[0] AS source_id
             FROM episode WHERE identity_keys CONTAINSANY $keys AND {RAW_VISIBLE} AND {filter}
             AND array::len((SELECT VALUE public_id FROM agent_source_identity WHERE episode_id = $parent.episode_id AND withdrawal_revision IS NONE AND {basis} LIMIT 1)) = 1
             AND (policy_tags IS NONE OR policy_tags IS NULL OR policy_tags = [] OR policy_tags CONTAINSANY $allowed_tags)
             ORDER BY source_id"),
            Some(vars)).await?;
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
            .search_agent_observations(query, allowed_tags, binding, literal, limit, self.pinned())
            .await
    }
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
        if !valid_source_id(public_id) {
            return Ok(None);
        }
        let basis = BASIS_VISIBLE.as_str();
        let rows = self
            .db
            .query(
                &format!("SELECT episode_id, {SOURCE_LINKS} AS based_on, ({RAW_VISIBLE}) AS raw_visible FROM agent_source_identity WHERE withdrawal_revision IS NONE AND public_id = $public_id AND {basis} LIMIT 1"),
                Some(json!({"public_id": public_id,"allowed_tags":allowed_tags})),
            )
            .await?;
        let rows = rows.as_array().ok_or_else(|| {
            MemoryError::Storage("source identity lookup returned invalid rows".into())
        })?;
        let Some(row) = rows.first() else {
            return Ok(None);
        };
        let sibling = if row["raw_visible"] == true {
            None
        } else {
            // Only a Knowledge-authorized, independent verbatim claim may
            // survive partial withdrawal. Never expose the mixed source.
            let Some(a) = assertion.filter(|a| {
                a.source == public_id && a.quote == a.content && !a.quote.trim().is_empty()
            }) else {
                return Ok(None);
            };
            Some(a)
        };
        let record_id = row
            .get("episode_id")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                MemoryError::Storage("source identity has invalid episode mapping".into())
            })?;
        crate::storage::require_record_kind(record_id, "episode")?;
        let key = record_id
            .strip_prefix("episode:")
            .ok_or_else(|| MemoryError::Storage("invalid episode mapping".into()))?;
        let mut vars = json!({"key":key});
        let filter = temporal_filter(snapshot, &mut vars);
        let source = self
            .db
            .query_rows(
                &format!("SELECT *, ({CREATION} LIMIT 1)[0] AS recorded_at FROM type::record('episode',$key) WHERE {filter}"),
                Some(vars),
            )
            .await?
            .into_iter()
            .next();
        let Some(mut source) = source else {
            if snapshot.is_some() {
                return Ok(None);
            }
            return Err(MemoryError::Storage(
                "source identity points to a missing episode".into(),
            ));
        };
        if source["episode_id"] != record_id {
            return Err(MemoryError::Storage("episode identity mismatch".into()));
        }
        if let Some(a) = sibling {
            if !source["content"]
                .as_str()
                .is_some_and(|body| body.lines().any(|line| line == a.quote))
            {
                return Ok(None);
            }
            source["content"] = json!(a.quote);
            source["source_info"] = json!({"based_on":[]});
            for key in [
                "agent_interpretation",
                "declared_origin",
                "external_source_ref",
            ] {
                source[key] = Value::Null;
            }
        } else {
            source["source_info"] = row.clone();
        }
        Ok(Some(source))
    }

    /// Internal lexical lookup under current source and dependency visibility.
    /// The caller still enforces the operation grant.
    async fn search_agent_observations(
        &self,
        query: &str,
        allowed_tags: &[String],
        binding: Option<&IdentityEvidence>,
        literal: Option<&str>,
        limit: usize,
        snapshot: Option<&ObservationSnapshot<'_>>,
    ) -> Result<Vec<ObservationCandidate>, MemoryError> {
        // A shared match is one source, not two independent pieces of evidence.
        let (predicate, score) = if literal.is_some() {
            (
                "(content @1@ $query OR content @2@ $literal)",
                "math::max([search::score(1) ?? 0, search::score(2) ?? 0])",
            )
        } else {
            ("content @1@ $query", "search::score(1)")
        };
        let mut vars = json!({
            "query": observation_fts_query(query), "literal": literal.map(observation_fts_query),
            "allowed_tags": allowed_tags,
            "unbound": binding.is_none(), "origin": binding.and_then(|b| b.name_origin.as_deref()), "limit": limit
        });
        let filter = temporal_filter(snapshot, &mut vars);
        let description = descriptive_query(query, binding, literal);
        // Keep recency for short lookups and bound names. An alias and
        // its canonical form must not compete on their token frequencies.
        let (score, ties) = if snapshot.is_none() {
            (score, "")
        } else if binding.is_none()
            && description.is_some()
            && query.split_whitespace().count() <= DescriptiveQuery::MAX_TERMS + 1
        {
            (LOCAL_RELEVANCE, "revision DESC,")
        } else {
            ("known_revision", "")
        };
        let basis = BASIS_VISIBLE.as_str();
        // Rank small references first. Only the bounded page needs full
        // episode content and creation timestamps. A dependency is not a vote.
        let eligible = |predicate: &str| {
            format!(
            "episode WHERE {predicate} AND {RAW_VISIBLE} AND {filter}
             AND ($unbound OR (name_origin ?? NULL) = $origin)
             AND (policy_tags IS NONE OR policy_tags IS NULL OR policy_tags = [] OR policy_tags CONTAINSANY $allowed_tags)"
        )
        };
        let select = |fields: &str, from: &str, ties: &str| {
            format!(
                "SELECT VALUE (SELECT *, $parent.source_info AS source_info,
                    record::id(id) AS record_key, ({CREATION} LIMIT 1)[0] AS recorded_at FROM ONLY $parent.id)
                 FROM (SELECT *, (array::len(source_info.based_on) > 0) AS derived FROM (
                    SELECT {fields},
                        (SELECT public_id, {SOURCE_LINKS} AS based_on FROM agent_source_identity
                            WHERE episode_id = $parent.episode_id AND withdrawal_revision IS NONE AND {basis} LIMIT 1)[0] AS source_info
                    FROM {from}
                 ) WHERE source_info IS NOT NONE
                 ORDER BY derived ASC, score DESC, {ties} episode_id ASC LIMIT $limit)"
            )
        };
        let strict = select(
            &format!("id, episode_id, known_revision AS revision, {score} AS score"),
            &eligible(predicate),
            ties,
        );
        let mut rows = self.db.query(&strict, Some(vars.clone())).await?;
        let invalid_rows = || MemoryError::Storage("source search returned invalid rows".into());
        let rows = rows.as_array_mut().ok_or_else(invalid_rows)?;
        // An explicit refinement may fill the remaining page after strict
        // matches. Exclude those IDs before LIMIT, under the same policy.
        if rows.len() < limit
            && let Some(description) = description
            && (rows.is_empty() || snapshot.is_some_and(|view| view.include_partial))
        {
            let mut predicate = description.predicate(&mut vars, predicate);
            if !rows.is_empty() {
                vars["excluded"] =
                    Value::Array(rows.iter().map(|row| row["episode_id"].clone()).collect());
                vars["limit"] = json!(limit - rows.len());
                predicate.push_str(" AND episode_id NOT IN $excluded");
            }
            vars["terms"] = json!(description.terms.join(" "));
            vars["topic"] = json!(description.topic);
            vars["alias"] = json!(description.alias);
            // Reject insufficient coverage before the per-source dependency
            // lookup. Count distinct stems, never occurrences. For ties favor
            // a topic in the opening 16 words, then a shorter note. Neither
            // signal changes with future inserts into a pinned snapshot.
            let candidates = format!(
                "(SELECT id, episode_id, array::len(array::intersect(array::distinct(tokens), terms)) AS score,
                    array::len(terms) AS total, array::len(tokens) AS size,
                    (opening CONTAINSALL search::analyze('memory_fts', $topic)
                        OR ($alias != NULL AND opening CONTAINSALL search::analyze('memory_fts', $alias))) AS focused
                  FROM (SELECT id, episode_id, search::analyze('memory_fts', content) AS tokens,
                        search::analyze('memory_fts', array::join(string::words(content)[0..16], ' ')) AS opening,
                        array::distinct(search::analyze('memory_fts', $terms)) AS terms
                    FROM {})) WHERE score >= 2 AND score * 2 >= total",
                eligible(&predicate)
            );
            let partial = select(
                "id, episode_id, score, focused, size",
                &candidates,
                "focused DESC, size ASC,",
            );
            let mut more = self.db.query(&partial, Some(vars)).await?;
            rows.append(more.as_array_mut().ok_or_else(invalid_rows)?);
        }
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
                .ok_or_else(|| {
                    MemoryError::Storage("source episode has no identity mapping".into())
                })?;
            results.push(observation_candidate(row, public_id)?);
        }
        Ok(results)
    }
}
