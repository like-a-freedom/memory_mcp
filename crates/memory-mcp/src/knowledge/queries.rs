//! SurrealDB query builders for the knowledge domain.
//!
//! These used to live in `storage::queries`, next to the table-generic
//! `select_one`/`create`/`update`. That put SQL for a fact, an edge and a
//! community inside the platform, and `the_storage_platform_names_no_domain_table`
//! in `tests/knowledge_read_scopes.rs` is what noticed.
//!
//! `BI_TEMPORAL_WHERE` is imported from [`crate::shared::temporal`] rather
//! than defined here: it is a domain invariant three modules filter on, and
//! a copy per owner would be a copy to keep in step.

use serde_json::{Value, json};
use std::sync::LazyLock;

use crate::shared::record::split_record_id;
use crate::shared::temporal::{
    BI_TEMPORAL_WHERE, visibility_clause as build_fact_visibility_clause,
};
use crate::storage::GraphDirection;
use crate::storage::helpers::normalize_surreal_json;
use crate::storage::queries::build_set_assignments;

pub(crate) const READABLE_TAGS: &str = "($allowed_tags IS NULL OR policy_tags IS NONE
    OR policy_tags IS NULL OR policy_tags = [] OR policy_tags CONTAINSANY $allowed_tags)";

// Start at a source identity. A missing, withdrawn or partially withdrawn
// parent makes the entire raw derivation unsafe. Overflow and cycles fail closed.
// In the fold, bind each lookup key to a scalar. On SurrealDB 4.1.5 a
// correlated IN $parents and a nested $parent.episode_id can scan both
// tables for every candidate. Check the entire frontier in this snapshot
// and retain an overflow edge even when several paths share a root.
const CHECK_BASIS_LEVEL: &str = "|$edges, $step| {
    IF $edges = NONE OR $edges = [] { RETURN $edges; };
    IF array::len($edges) > 64 { RETURN NONE; };
    LET $tags = $allowed_tags ?? [];
    LET $origins = array::map($edges, |$ref| {
        IF !string::starts_with($ref,'claim_') { RETURN $ref; };
        LET $ids = SELECT VALUE type::record('claim',string::slice(claim_id,6))
            FROM agent_assertion_projection WHERE public_id=$ref LIMIT 65;
        IF array::len($ids)=0 OR array::len($ids)>64 { RETURN NONE; };
        LET $claims = SELECT source_episode_id,source_fact_id FROM $ids
            WHERE known_revision IS NOT NONE AND corrected_by IS NONE AND closed_revision IS NONE
                AND validity_source != 'unknown'
                AND (valid_from IS NONE OR valid_from IS NULL OR valid_from <= time::now())
                AND (valid_to IS NONE OR valid_to IS NULL OR valid_to > time::now())
                AND (policy_tags IS NONE OR policy_tags IS NULL OR policy_tags = [] OR policy_tags CONTAINSANY $tags);
        IF array::len($claims)=0 { RETURN NONE; };
        LET $facts = SELECT VALUE source_episode FROM fact WHERE fact_id IN $claims.source_fact_id
            AND known_revision IS NOT NONE AND closed_revision IS NONE AND t_valid <= time::now()
            AND (policy_tags IS NONE OR policy_tags IS NULL OR policy_tags = [] OR policy_tags CONTAINSANY $tags) LIMIT 1;
        IF array::len($facts)=0 OR $facts[0] != $claims[0].source_episode_id { RETURN NONE; };
        RETURN (SELECT VALUE public_id FROM agent_source_identity WHERE episode_id=$facts[0] LIMIT 1)[0];
    });
    LET $parents = array::distinct($origins);
    IF $parents CONTAINS NONE { RETURN NONE; };
    RETURN array::fold($parents, [], |$pending, $source| {
        IF $pending IS NONE OR array::len($pending)>64 { RETURN NONE; };
        LET $episode_key = (SELECT VALUE episode_id FROM agent_source_identity
            WHERE public_id = $source AND withdrawal_revision IS NONE LIMIT 1)[0];
        IF $episode_key IS NONE { RETURN NONE; };
        LET $visible = SELECT VALUE episode_id FROM episode WHERE episode_id = $episode_key
            AND (policy_tags IS NONE OR policy_tags IS NULL OR policy_tags = []
                 OR policy_tags CONTAINSANY $tags) LIMIT 1;
        IF array::len($visible) != 1 { RETURN NONE; };
        LET $withdrawals = SELECT VALUE revision FROM agent_claim_withdrawal
            WHERE source_episode_id = $episode_key LIMIT 1;
        IF array::len($withdrawals) != 0 { RETURN NONE; };
        LET $next = SELECT VALUE target_source_id FROM agent_source_dependency
            WHERE source_id = $source LIMIT 65;
        RETURN array::concat($pending, $next);
    });
}";

pub(crate) fn basis_check(initial_edges: &str) -> String {
    format!("array::fold(<array>0..7, {initial_edges}, {CHECK_BASIS_LEVEL}) = []")
}

/// Visibility only needs membership and the overflow edge. Sorting these
/// rows can make the database walk the target-first index for every source.
pub(crate) fn basis_edges(source: &str) -> String {
    format!(
        "(SELECT VALUE target_source_id FROM agent_source_dependency
            WHERE source_id = {source} LIMIT 65)"
    )
}

pub(crate) static BASIS_VISIBLE: LazyLock<String> =
    LazyLock::new(|| basis_check(&basis_edges("$parent.public_id")));

// The parent is the candidate row. Missing identities on legacy records
// do not exempt them from a selective withdrawal.
pub(crate) fn withheld_source(field: &str) -> String {
    let basis = BASIS_VISIBLE.as_str();
    format!(
        "array::len((SELECT VALUE revision FROM agent_claim_withdrawal
        WHERE source_episode_id = $parent.{field} LIMIT 1)) > 0
        OR array::len((SELECT VALUE public_id FROM agent_source_identity
            WHERE episode_id = $parent.{field}
            AND (withdrawal_revision IS NOT NONE OR !({basis})) LIMIT 1)) > 0"
    )
}

static EDGE_VISIBLE: LazyLock<String> = LazyLock::new(|| {
    let withheld = withheld_source("provenance.source_episode_id");
    format!("(provenance.source_episode_id IS NONE OR !({withheld}))")
});

pub(crate) const NONSEMANTIC_FACT_PROJECTION: &str = "fact_id, fact_type, content, quote, source_episode, t_valid, t_ingested, \
     t_invalid, t_invalid_ingested, confidence, index_keys, access_count, last_accessed, \
     entity_links, scope, policy_tags, provenance";

/// Selects every fact row needed by nonsemantic retrieval without returning its vector payload.
pub fn build_scan_nonsemantic_facts_query() -> String {
    format!("SELECT id, {NONSEMANTIC_FACT_PROJECTION} FROM fact")
}

/// Selects every nonsemantic fact visible at a bi-temporal cutoff without returning its vector payload.
pub fn build_scan_nonsemantic_facts_as_of_query(cutoff: &str) -> (String, Value) {
    let visibility = build_fact_visibility_clause("$cutoff");
    (
        format!("SELECT id, {NONSEMANTIC_FACT_PROJECTION} FROM fact WHERE {visibility}"),
        json!({ "cutoff": cutoff }),
    )
}

/// Selects only facts whose source revision is visible at one exact knowledge
/// boundary and whose valid-time interval contains the requested valid time.
/// This deliberately excludes legacy rows with no revision provenance.
pub(crate) fn build_select_facts_at_revision_query(
    valid_at: &str,
    known_revision: i64,
    query_contains: Option<&str>,
    limit: i32,
    fact_types: &[String],
    allowed_tags: Option<&[String]>,
) -> (String, Value) {
    // Historical candidate discovery must not depend on `index_keys`: the
    // embedding/reindex jobs can rewrite that mutable projection after the
    // requested snapshot. Fact content is immutable after creation and is the
    // only lexical selector used by this conservative path.
    let projection = "fact_id, fact_type, content, quote, source_episode, t_valid, t_ingested, \
        t_invalid, t_invalid_ingested, confidence, \
        entity_links, scope, policy_tags, provenance, known_revision, closed_revision";
    let mut clauses = vec![
        "known_revision IS NOT NONE".to_string(),
        "known_revision <= $known_revision".to_string(),
        "t_valid <= type::datetime($valid_at)".to_string(),
        "(closed_revision IS NONE OR closed_revision > $known_revision OR t_invalid IS NONE OR t_invalid > type::datetime($valid_at))".to_string(),
    ];
    clauses.push(READABLE_TAGS.to_owned());
    let mut vars = serde_json::Map::from_iter([
        ("allowed_tags".to_string(), json!(allowed_tags)),
        ("valid_at".to_string(), json!(valid_at)),
        ("known_revision".to_string(), json!(known_revision)),
        ("limit".to_string(), json!(limit.max(1))),
    ]);
    clauses.push(format!(
        "($allowed_tags IS NULL OR array::len((SELECT VALUE episode_id FROM episode
        WHERE episode_id = $parent.source_episode AND !{READABLE_TAGS} LIMIT 1)) = 0)"
    ));
    if !fact_types.is_empty() {
        clauses.push("fact_type IN $fact_types".to_string());
        vars.insert("fact_types".to_string(), json!(fact_types));
    }
    if let Some(query) = query_contains.filter(|query| !query.trim().is_empty()) {
        // Current global FTS statistics cannot rank a historical snapshot.
        // Membership uses immutable content; order uses revision-visible fields.
        clauses.push(TextIndex::HistoricalFact.matches(query).0);
        vars.insert("query".to_string(), json!(query));
    }
    (
        format!(
            "SELECT {projection} FROM fact WHERE {} ORDER BY t_valid DESC, fact_id ASC LIMIT $limit",
            clauses.join(" AND ")
        ),
        Value::Object(vars),
    )
}

/// The temporal columns a fact carries, and an edge's, which are the same.
pub const FACT_TEMPORAL_FIELDS: &[&str] = &[
    "t_valid",
    "t_ingested",
    "t_invalid",
    "t_invalid_ingested",
    "last_accessed",
    "embedding_updated_at",
];

/// The temporal columns the claim tables carry.
///
/// They live here because a `SET` clause written against them is knowledge's
/// SQL. `DbClient::create` and `build_upsert_query` take the list from the
/// caller rather than looking it up, because which columns are datetimes is a
/// property of the table and the table belongs to a context.
pub const CLAIM_TEMPORAL_FIELDS: &[&str] = &[
    "observed_at",
    "valid_from",
    "valid_to",
    "t_ingested",
    "t_invalid_ingested",
];
pub const CLAIM_JOB_TEMPORAL_FIELDS: &[&str] = &[
    "lease_expires_at",
    "created_at",
    "started_at",
    "updated_at",
    "completed_at",
    "processed",
];
pub const CLAIM_RELATION_TEMPORAL_FIELDS: &[&str] =
    &["evaluated_at", "t_ingested", "t_invalid_ingested"];

/// The temporal columns a triple carries. Not the fact set: `triple` has no
/// `t_valid` and is not queried by validity interval.
pub const TRIPLE_TEMPORAL_FIELDS: &[&str] = &["t_ingested", "t_invalid", "t_invalid_ingested"];

/// The entity table has no datetime columns: an id, a type, a canonical name
/// and its aliases. Empty rather than a copy of the fact set, because a name
/// that is not a column is inert while a missing one is not — an entity
/// payload carrying `updated_at` would be written as a string into a column
/// SurrealDB would have to coerce.
pub const ENTITY_TEMPORAL_FIELDS: &[&str] = &[];

/// The temporal columns a community carries.
pub const COMMUNITY_TEMPORAL_FIELDS: &[&str] = &["updated_at"];

fn fact_query_filters(
    cutoff: &str,
    limit: i32,
    fact_types: &[String],
) -> (String, serde_json::Map<String, Value>) {
    let mut where_clauses = vec![BI_TEMPORAL_WHERE.to_string()];

    let mut vars = serde_json::Map::from_iter([
        ("cutoff".to_string(), json!(cutoff)),
        ("limit".to_string(), json!(limit)),
    ]);

    if !fact_types.is_empty() {
        vars.insert("fact_types".to_string(), json!(fact_types));
        where_clauses.push("fact_type IN $fact_types".to_string());
    }

    let base_where = where_clauses.join(" AND ");
    (base_where, vars)
}

fn hydrated_fact_projection() -> String {
    NONSEMANTIC_FACT_PROJECTION
        .split(',')
        .map(str::trim)
        .map(|field| match field {
            "fact_id" | "t_valid" => field.to_owned(),
            _ => format!("record.{field} AS {field}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Keep the same native predicate and scoring rule for bulk and single reads.
/// Historical reads retain their revision order and ignore the corpus score.
pub(crate) enum TextIndex {
    Fact,
    HistoricalFact,
    Community,
}

impl TextIndex {
    pub(crate) fn matches(&self, query: &str) -> (String, &'static str) {
        let clause = |text, slot, whole_word: Option<&str>| {
            let value = surreal_string_literal(text);
            let matches = |field: &str| {
                let indexed = format!("{field} @{slot}@ {value}");
                let Some(word) = whole_word else {
                    return indexed;
                };
                let pattern = surreal_string_literal(word);
                let guard = if field == "index_keys" {
                    format!("array::any(index_keys ?? [], |$key| string::matches($key, {pattern}))")
                } else {
                    format!("string::matches({field}, {pattern})")
                };
                format!("({indexed} AND {guard})")
            };
            match self {
                Self::Fact => format!("({} OR {})", matches("content"), matches("index_keys")),
                Self::HistoricalFact => matches("content"),
                Self::Community => matches("summary"),
            }
        };
        let primary = clause(query, 1, None);
        match crate::shared::search::russian_noun_surface(query) {
            Some(surface) => (
                format!(
                    "({primary} OR {})",
                    clause(&surface.query, 2, surface.whole_word.as_deref())
                ),
                "math::max([search::score(1) ?? 0, search::score(2) ?? 0])",
            ),
            None => (primary, "search::score(1)"),
        }
    }
}

pub fn build_select_facts_filtered_query(
    cutoff: &str,
    query_contains: Option<&str>,
    limit: i32,
    fact_types: &[String],
) -> (String, Value) {
    let (base_where, mut vars) = fact_query_filters(cutoff, limit, fact_types);

    let sql = if let Some(query) = query_contains.filter(|query| !query.trim().is_empty()) {
        let (matches, score) = TextIndex::Fact.matches(query);
        // Keep the query in the vars object for instrumentation and test
        // doubles; SurrealDB 3.0 uses the escaped literal in MATCHES above.
        vars.insert("query".to_string(), json!(query));
        // SurrealDB sorts before projecting a SELECT's fields. A separate
        // projection boundary keeps full text/quotes/vectors out of sort runs;
        // only the limited winners are hydrated in this statement's read view.
        let projection = hydrated_fact_projection();
        format!(
            "SELECT {projection}, ft_score FROM (SELECT id AS record, fact_id, t_valid, {score} AS ft_score FROM fact WHERE {base_where} AND {matches}) ORDER BY ft_score DESC, t_valid DESC, fact_id ASC LIMIT $limit"
        )
    } else {
        format!(
            "SELECT {NONSEMANTIC_FACT_PROJECTION} FROM fact WHERE {base_where} ORDER BY t_valid DESC, fact_id ASC LIMIT $limit"
        )
    };

    (sql, Value::Object(vars))
}

/// Limit each lexical term before the first-hit union, then hydrate only
/// new identities in the same statement's read view. Never refill a term's
/// limit after deduplication. `seen` carries only earlier batches' identities.
pub(crate) fn build_select_lexical_candidate_batch_query(
    cutoff: &str,
    terms: &[String],
    limit: i32,
    fact_types: &[String],
    seen: &[String],
) -> (String, Value) {
    let (base_where, mut vars) = fact_query_filters(cutoff, limit, fact_types);
    vars.insert("seen".into(), json!(seen));
    // Every term needs its own narrow sort input. Deduplicating afterwards
    // cannot undo a wide pre-projection sort inside an individual term read.
    let groups = terms.iter().enumerate().map(|(term_rank, term)| {
        let (matches, score) = TextIndex::Fact.matches(term);
        format!("(SELECT record, fact_id, t_valid, ft_score, term_rank FROM (SELECT id AS record, fact_id, t_valid, {score} AS ft_score, {term_rank} AS term_rank FROM fact WHERE {base_where} AND {matches}) ORDER BY ft_score DESC, t_valid DESC, fact_id ASC LIMIT $limit)")
    }).collect::<Vec<_>>().join(", ");
    let projection = hydrated_fact_projection();
    (
        format!(
            "SELECT {projection}, ft_score FROM (SELECT hit[2] AS record, hit[4] AS fact_id, hit[3] AS t_valid, hit[1] AS ft_score, hit[0] AS term_rank FROM (SELECT fact_id, array::min([term_rank, ft_score, record, t_valid, fact_id]) AS hit FROM array::flatten([{groups}]) GROUP BY fact_id) ORDER BY term_rank ASC, ft_score DESC, t_valid DESC, fact_id ASC) WHERE fact_id NOT IN $seen"
        ),
        Value::Object(vars),
    )
}

/// Escapes a user-provided value as a SurrealQL double-quoted string literal.
///
/// SurrealDB 3.0 does not evaluate bound variables as MATCHES operands, so
/// full-text queries must use a literal while all ordinary filters remain bound.
pub(crate) fn surreal_string_literal(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len() + 2);
    escaped.push('"');
    for character in value.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            '\u{08}' => escaped.push_str("\\b"),
            '\u{0C}' => escaped.push_str("\\f"),
            character if character.is_control() => {
                use std::fmt::Write;
                let _ = write!(escaped, "\\u{:04x}", character as u32);
            }
            character => escaped.push(character),
        }
    }
    escaped.push('"');
    escaped
}

pub fn build_select_facts_by_entity_links_query(
    cutoff: &str,
    entity_links: &[String],
    limit: i32,
) -> (String, Value) {
    (
        format!(
            "SELECT {NONSEMANTIC_FACT_PROJECTION} FROM fact WHERE {BI_TEMPORAL_WHERE} AND entity_links CONTAINSANY $entity_links ORDER BY t_valid DESC LIMIT $limit"
        ),
        json!({
            "cutoff": cutoff,
            "entity_links": entity_links,
            "limit": limit,
        }),
    )
}

/// Build a query to find nearest-neighbor facts via vector similarity (ANN).
pub fn build_select_facts_ann_query(
    cutoff: &str,
    query_vec: &[f64],
    limit: i32,
) -> (String, Value) {
    let ann_limit = limit.max(1);
    // HNSW ef_search defaults to 4 * K for better recall
    let ef_search = (ann_limit * 4).max(16);
    let sql = format!(
        "SELECT id, {NONSEMANTIC_FACT_PROJECTION}, vector::similarity::cosine(embedding, $query_vec) AS sem_score \
         FROM fact \
         WHERE embedding IS NOT NONE \
           AND embedding IS NOT NULL \
           AND {BI_TEMPORAL_WHERE} \
           AND embedding <|{ann_limit}, {ef_search}|> $query_vec \
         ORDER BY sem_score DESC \
         LIMIT $limit"
    );
    (
        sql,
        json!({
            "cutoff": cutoff,
            "query_vec": query_vec,
            "limit": limit,
        }),
    )
}

pub fn build_select_active_facts_query(cutoff: &str, limit: i32) -> (String, Value) {
    active_fact_rows(cutoff, limit, NONSEMANTIC_FACT_PROJECTION)
}

pub(crate) fn active_fact_sources(cutoff: &str, limit: i32) -> (String, Value) {
    active_fact_rows(cutoff, limit, "source_episode, t_valid")
}

fn active_fact_rows(cutoff: &str, limit: i32, projection: &str) -> (String, Value) {
    let visibility = build_fact_visibility_clause("$cutoff");
    (
        format!(
            "SELECT {projection} FROM fact WHERE {visibility} ORDER BY t_valid ASC LIMIT $limit"
        ),
        json!({"cutoff": cutoff, "limit": limit}),
    )
}

/// Selects the original table-scan prefix used by the map-view hub ranking.
pub fn build_select_hub_candidates_query(limit: usize) -> (String, Value) {
    (
        "SELECT * FROM entity LIMIT $limit".to_string(),
        json!({ "limit": limit }),
    )
}

pub fn build_select_active_facts_by_episode_query(
    episode_id: &str,
    cutoff: &str,
    limit: i32,
) -> (String, Value) {
    let visibility = crate::shared::temporal::visibility_clause("$cutoff");
    let sql = format!(
        "SELECT {NONSEMANTIC_FACT_PROJECTION} FROM fact WHERE source_episode = $episode_id AND {visibility} LIMIT $limit"
    );
    (
        sql,
        json!({ "episode_id": episode_id, "cutoff": cutoff, "limit": limit }),
    )
}

/// Selects one independently limited active-fact group for each source episode.
pub fn build_select_active_facts_by_episodes_query(
    episode_ids: &[String],
    cutoff: &str,
    limit: i32,
) -> (String, Value) {
    let visibility = crate::shared::temporal::visibility_clause("$cutoff");
    let mut vars = serde_json::Map::from_iter([
        ("cutoff".to_string(), json!(cutoff)),
        ("limit".to_string(), json!(limit)),
    ]);
    let groups = episode_ids
        .iter()
        .enumerate()
        .map(|(index, episode_id)| {
            vars.insert(format!("episode_{index}"), json!(episode_id));
            format!(
                "(SELECT {NONSEMANTIC_FACT_PROJECTION} FROM fact WHERE source_episode = $episode_{index} AND {visibility} LIMIT $limit)"
            )
        })
        .collect::<Vec<_>>();
    (
        format!("RETURN [{}]", groups.join(", ")),
        Value::Object(vars),
    )
}

pub fn build_has_active_facts_by_episode_query(episode_id: &str, cutoff: &str) -> (String, Value) {
    let visibility = crate::shared::temporal::visibility_clause("$cutoff");
    let sql = format!(
        "SELECT VALUE id FROM fact WHERE source_episode = $episode_id AND {visibility} LIMIT 1"
    );
    (sql, json!({ "episode_id": episode_id, "cutoff": cutoff }))
}

/// Selects source episodes with at least one fact visible at the temporal cutoff.
pub fn build_episode_ids_with_active_facts_query(
    episode_ids: &[String],
    cutoff: &str,
) -> (String, Value) {
    let visibility = crate::shared::temporal::visibility_clause("$cutoff");
    (
        format!(
            "SELECT source_episode FROM fact WHERE source_episode IN $episode_ids AND {visibility} GROUP BY source_episode"
        ),
        json!({ "episode_ids": episode_ids, "cutoff": cutoff }),
    )
}

/// Selects the fields consumed by the confidence-decay lifecycle pass.
pub fn build_select_decay_facts_query(cutoff: &str, limit: i32) -> (String, Value) {
    let visibility = build_fact_visibility_clause("$cutoff");
    (
        format!(
            "SELECT fact_id, t_valid, t_invalid, confidence, access_count, last_accessed FROM fact WHERE {visibility} ORDER BY t_valid ASC LIMIT $limit"
        ),
        json!({"cutoff": cutoff, "limit": limit}),
    )
}

pub fn build_select_edges_filtered_page_query(
    cutoff: &str,
    limit: usize,
    start: usize,
) -> (String, Value) {
    (
        format!(
            "SELECT * FROM edge WHERE {BI_TEMPORAL_WHERE} AND {} ORDER BY in ASC, out ASC, t_valid DESC LIMIT $limit START $start",
            EDGE_VISIBLE.as_str()
        ),
        json!({ "cutoff": cutoff, "limit": limit, "start": start }),
    )
}

pub fn build_select_communities_by_member_entities_query(
    member_entities: &[String],
) -> (String, Value) {
    (
        "SELECT * FROM community WHERE member_entities CONTAINSANY $members ORDER BY community_id ASC".to_string(),
        json!({"members": member_entities}),
    )
}

pub fn build_select_edge_neighbors_query(
    node_id: &str,
    cutoff: &str,
    direction: GraphDirection,
) -> (String, Value) {
    let node_field = match direction {
        // For `RELATE from -> edge -> to`, incoming edges to `node_id` place the
        // node on the `out` side, while outgoing edges place it on `in`.
        GraphDirection::Incoming => "out",
        GraphDirection::Outgoing => "in",
    };

    let (predicate, vars) = bind_record_equality(node_field, node_id, cutoff);

    (
        format!(
            "SELECT in, out, relation FROM edge WHERE {predicate} AND {BI_TEMPORAL_WHERE} AND {} ORDER BY in ASC, out ASC, t_valid DESC",
            EDGE_VISIBLE.as_str()
        ),
        vars,
    )
}

/// Binds one side of a record-equality predicate and returns its SQL operand.
///
/// On SurrealDB 3.3 a `<record> $param` cast folds to a literal *after*
/// index selection and is answered with a TableScan; `type::record($table,
/// $key)` over two bound strings is an IndexScan at plan time. The cast also
/// parses its input as a record-id literal and truncates the key at the first
/// character outside `[A-Za-z0-9_]`, so it can silently name the wrong record.
/// A value that is not a record id has no table/key pair to bind and keeps the
/// cast.
///
/// `var_prefix` names the bound variables: `{prefix}_table`/`{prefix}_key` on
/// the split path, `{prefix}_id` on the fallback. Both callers that need a
/// two-sided predicate (the triple lookup and the RELATE endpoints) use `in`
/// and `out`; the single-sided neighbor predicates use `node`.
fn bind_record_operand(
    value: &str,
    var_prefix: &str,
    vars: &mut serde_json::Map<String, Value>,
) -> String {
    match split_record_id(value) {
        Some((table, key)) => {
            vars.insert(format!("{var_prefix}_table"), json!(table));
            vars.insert(format!("{var_prefix}_key"), json!(key));
            format!("type::record(${var_prefix}_table, ${var_prefix}_key)")
        }
        None => {
            vars.insert(format!("{var_prefix}_id"), json!(value));
            format!("<record> ${var_prefix}_id")
        }
    }
}

/// Binds `{field} = <record value>` so the predicate stays index-safe.
fn bind_record_equality(field: &str, value: &str, cutoff: &str) -> (String, Value) {
    let mut vars = serde_json::Map::from_iter([("cutoff".to_string(), json!(cutoff))]);
    let operand = bind_record_operand(value, "node", &mut vars);
    (format!("{field} = {operand}"), Value::Object(vars))
}

/// Finds an entity by one of its aliases.
///
/// `CONTAINSANY [$alias]` is index-compatible with the array-element index
/// `entity_aliases` (`FIELDS aliases.*`). SurrealDB 4 may still choose a table
/// scan for the production `LIMIT 1` query shape; coverage tests isolate the
/// membership predicate when asserting index eligibility.
pub fn build_select_entity_by_alias_query(alias: &str) -> (String, Value) {
    (
        "SELECT entity_id FROM entity WHERE aliases CONTAINSANY [$alias] LIMIT 1".to_string(),
        json!({ "alias": alias }),
    )
}

fn edge_endpoints(entity_ids: &[String], vars: &mut serde_json::Map<String, Value>) -> String {
    if entity_ids.is_empty() {
        return "false".into();
    }
    entity_ids
        .iter()
        .enumerate()
        .map(|(index, entity_id)| {
            let operand = bind_record_operand(entity_id, &format!("entity_{index}"), vars);
            format!("(in = {operand} OR out = {operand})")
        })
        .collect::<Vec<_>>()
        .join(" OR ")
}

pub(super) fn withheld_endpoints(entity_ids: &[String]) -> (String, Value) {
    let mut vars = serde_json::Map::new();
    let predicates = edge_endpoints(entity_ids, &mut vars);
    (
        format!(
            "SELECT in, out FROM edge WHERE ({predicates}) AND provenance.source_episode_id IS NOT NONE AND ({})",
            withheld_source("provenance.source_episode_id")
        ),
        Value::Object(vars),
    )
}

pub fn build_select_edge_neighbors_for_entities_query(
    entity_ids: &[String],
    cutoff: &str,
) -> (String, Value) {
    let mut vars = serde_json::Map::new();
    vars.insert("cutoff".to_string(), json!(cutoff));
    let predicates = edge_endpoints(entity_ids, &mut vars);

    // Materialize only indexed neighbors before applying time visibility. A
    // normal nested SELECT is pushed down by the engine and rebuilds a global
    // t_valid bitmap for every small endpoint batch. The closure is an explicit
    // barrier within this statement's read view; no endpoint or temporal cap.
    let visibility = crate::shared::temporal::visibility_clause_on_record("$edge", "$cutoff");
    (
        format!(
            "SELECT in, out, relation FROM array::filter((SELECT in, out, relation, t_valid, t_ingested, t_invalid, t_invalid_ingested, provenance.source_episode_id AS source_episode FROM edge WHERE ({predicates})), |$edge| {visibility}) WHERE source_episode IS NONE OR !({}) ORDER BY in ASC, out ASC, t_valid DESC",
            withheld_source("source_episode")
        ),
        Value::Object(vars),
    )
}

pub fn build_select_graph_edge_neighbors_query(
    node_id: &str,
    cutoff: &str,
    direction: GraphDirection,
) -> (String, Value) {
    let node_field = match direction {
        GraphDirection::Incoming => "out",
        GraphDirection::Outgoing => "in",
    };

    let (predicate, vars) = bind_record_equality(node_field, node_id, cutoff);

    (
        format!(
            "SELECT edge_id, id, in, out, relation, origin, confidence, t_valid, t_ingested, provenance.source_episode_id AS source_episode FROM edge WHERE {predicate} AND {BI_TEMPORAL_WHERE} ORDER BY in ASC, out ASC, t_valid DESC"
        ),
        vars,
    )
}

/// Binds both ends of an exact-triple lookup so each stays index-safe.
///
/// Every fact write probes for an identical edge through this, so a TableScan
/// here is paid twice per write. See `bind_record_operand` for why the
/// two-part binding matters.
pub fn build_select_edges_for_triple_query(
    in_id: &str,
    relation: &str,
    out_id: &str,
) -> (String, Value) {
    let mut vars = serde_json::Map::from_iter([("relation".to_string(), json!(relation))]);
    let in_operand = bind_record_operand(in_id, "in", &mut vars);
    let out_operand = bind_record_operand(out_id, "out", &mut vars);
    (
        format!(
            "SELECT * FROM edge WHERE in = {in_operand} AND relation = $relation AND out = {out_operand}"
        ),
        Value::Object(vars),
    )
}

pub fn build_relate_edge_query(
    edge_id: &str,
    from_id: &str,
    to_id: &str,
    content: Value,
) -> (String, Value) {
    let normalized = normalize_surreal_json(&content);
    let edge_record_literal = record_literal(edge_id);
    let (endpoint_bindings, endpoint_vars) = bind_record_endpoints(from_id, to_id);

    if let Value::Object(map) = normalized {
        let (assignments, mut vars) = build_set_assignments(FACT_TEMPORAL_FIELDS, map);
        let all_assignments = assignments;
        vars.insert("edge_id".to_string(), json!(edge_id));
        vars.extend(endpoint_vars);

        (
            format!(
                "{endpoint_bindings} RELATE $in -> {edge_record_literal} -> $out SET {} RETURN *",
                all_assignments.join(", ")
            ),
            Value::Object(vars),
        )
    } else {
        let mut vars = endpoint_vars;
        vars.insert("edge_id".to_string(), json!(edge_id));
        vars.insert("content".to_string(), normalized);

        (
            format!(
                "{endpoint_bindings} RELATE $in -> {edge_record_literal} -> $out SET content = $content RETURN *"
            ),
            Value::Object(vars),
        )
    }
}

/// Binds `$in`/`$out` for a RELATE, constructing both records in-query.
///
/// The `<record>` cast cannot be used here: it parses its input as a
/// record-id literal, so a key is truncated at the first character outside
/// `[A-Za-z0-9_]` and `entity:trip-a` is stored as the key `trip`. The edge
/// would then point at a record no entity is stored under, which is exactly
/// what `tests/record_id_integrity.rs` pins. See `bind_record_operand` for the
/// binding rule.
fn bind_record_endpoints(from_id: &str, to_id: &str) -> (String, serde_json::Map<String, Value>) {
    let mut vars = serde_json::Map::new();
    let from = bind_record_operand(from_id, "in", &mut vars);
    let to = bind_record_operand(to_id, "out", &mut vars);
    (format!("LET $in = {from}; LET $out = {to};"), vars)
}

fn record_literal(record_id: &str) -> String {
    record_id.split_once(':').map_or_else(
        || record_id.to_string(),
        |(table, key)| format!("{table}:⟨{key}⟩"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_select_facts_filtered_query_uses_safe_literal_for_fts_operand() {
        let (sql, vars) = build_select_facts_filtered_query(
            "2026-05-13T00:00:00Z",
            Some("Alice \"launch\""),
            10,
            &[],
        );

        assert!(sql.contains("search::score(1) AS ft_score"));
        assert!(sql.contains("content @1@ \"Alice \\\"launch\\\"\""));
        assert!(sql.contains("index_keys @1@ \"Alice \\\"launch\\\"\""));
        assert!(!sql.contains("@1@ $query"));
        assert!(!sql.contains("WHERE scope"));
        assert!(!sql.contains("AND scope"));
        assert!(!sql.contains("project"));
        assert_eq!(vars["limit"], 10);
    }

    #[test]
    fn revision_bounded_fact_query_avoids_mutable_lexical_and_heat_selectors() {
        let (sql, vars) = build_select_facts_at_revision_query(
            "2026-05-13T00:00:00Z",
            7,
            Some("archive cobalt"),
            11,
            &[],
            None,
        );

        assert!(sql.contains("known_revision <= $known_revision"));
        assert!(sql.contains("closed_revision > $known_revision"));
        assert!(sql.contains("t_valid <= type::datetime($valid_at)"));
        assert!(sql.contains("content @1@ \"archive cobalt\""));
        assert!(!sql.contains("index_keys"));
        assert!(!sql.contains("access_count"));
        assert!(!sql.contains("last_accessed"));
        assert_eq!(vars["known_revision"], 7);
        assert_eq!(vars["limit"], 11);
    }

    #[test]
    fn surreal_string_literal_escapes_surrealql_control_characters() {
        assert_eq!(
            surreal_string_literal("quote\" slash\\ newline\n"),
            "\"quote\\\" slash\\\\ newline\\n\""
        );
    }

    #[test]
    fn hub_candidate_query_limits_the_existing_unordered_entity_prefix() {
        let (sql, vars) = build_select_hub_candidates_query(36);

        assert_eq!(sql, "SELECT * FROM entity LIMIT $limit");
        assert_eq!(vars["limit"], json!(36));
    }

    #[test]
    fn archival_active_episode_query_preserves_full_bitemporal_visibility() {
        let ids = vec!["episode:one".to_string(), "episode:two".to_string()];
        let cutoff = "2026-06-01T00:00:00Z";
        let (sql, vars) = build_episode_ids_with_active_facts_query(&ids, cutoff);

        assert!(sql.contains("source_episode IN $episode_ids"), "{sql}");
        assert!(sql.contains("t_valid <= type::datetime($cutoff)"), "{sql}");
        assert!(
            sql.contains("t_ingested <= type::datetime($cutoff)"),
            "{sql}"
        );
        assert!(
            sql.contains("t_invalid_ingested > type::datetime($cutoff)"),
            "{sql}"
        );
        assert!(sql.contains("GROUP BY source_episode"), "{sql}");
        assert_eq!(vars["episode_ids"], json!(ids));
        assert_eq!(vars["cutoff"], cutoff);
    }

    #[test]
    fn build_select_edges_filtered_page_query_uses_limit_and_start_bindings() {
        let (sql, vars) = build_select_edges_filtered_page_query("2026-05-13T00:00:00Z", 250, 500);

        assert!(sql.contains("LIMIT $limit START $start"));
        assert!(sql.contains("ORDER BY in ASC, out ASC, t_valid DESC"));
        assert_eq!(vars["cutoff"], json!("2026-05-13T00:00:00Z"));
        assert_eq!(vars["limit"], json!(250));
        assert_eq!(vars["start"], json!(500));
    }

    #[test]
    fn entity_by_alias_uses_containsany_so_the_element_index_can_serve_it() {
        let (sql, vars) = build_select_entity_by_alias_query("al");
        assert!(sql.contains("aliases CONTAINSANY [$alias]"), "{sql}");
        assert!(!sql.contains("CONTAINS $alias"), "{sql}");
        assert_eq!(vars["alias"], "al");
    }

    #[test]
    fn edge_neighbors_binds_record_parts_not_cast() {
        let (sql, vars) = build_select_edge_neighbors_query(
            "entity:abc-123",
            "2026-01-01T00:00:00Z",
            GraphDirection::Outgoing,
        );
        assert!(
            sql.contains("= type::record($node_table, $node_key)"),
            "{sql}"
        );
        assert!(!sql.contains("<record>"), "cast must be gone: {sql}");
        assert_eq!(vars["node_table"], "entity");
        assert_eq!(vars["node_key"], "abc-123");
    }

    #[test]
    fn graph_edge_neighbors_binds_record_parts() {
        let (sql, vars) = build_select_graph_edge_neighbors_query(
            "fact:x9",
            "2026-01-01T00:00:00Z",
            GraphDirection::Incoming,
        );
        assert!(
            sql.contains("= type::record($node_table, $node_key)"),
            "{sql}"
        );
        assert!(!sql.contains("<record>"), "cast must be gone: {sql}");
        assert_eq!(vars["node_table"], "fact");
        assert_eq!(vars["node_key"], "x9");
    }

    #[test]
    fn neighbors_query_falls_back_to_cast_for_unsplit_id() {
        let (sql, vars) = build_select_edge_neighbors_query(
            "noid",
            "2026-01-01T00:00:00Z",
            GraphDirection::Incoming,
        );
        assert!(sql.contains("<record> $node_id"), "{sql}");
        assert_eq!(vars["node_id"], "noid");
    }

    #[test]
    fn relate_query_builds_endpoints_in_query_not_by_cast() {
        let (sql, vars) = build_relate_edge_query(
            "edge:abc",
            "entity:trip-a",
            "entity:trip-c",
            json!({"relation": "knows"}),
        );
        assert!(
            sql.contains("LET $in = type::record($in_table, $in_key);"),
            "{sql}"
        );
        assert!(
            sql.contains("LET $out = type::record($out_table, $out_key);"),
            "{sql}"
        );
        assert!(!sql.contains("<record>"), "{sql}");
        assert_eq!(vars["in_key"], "trip-a");
        assert_eq!(vars["out_key"], "trip-c");
    }

    #[test]
    fn relate_query_keeps_cast_for_an_unsplit_endpoint() {
        let (sql, vars) = build_relate_edge_query(
            "edge:abc",
            "noid",
            "entity:trip-c",
            json!({"relation": "knows"}),
        );
        assert!(sql.contains("LET $in = <record> $in_id;"), "{sql}");
        assert_eq!(vars["in_id"], "noid");
    }

    #[test]
    fn triple_lookup_binds_record_parts_for_both_ends() {
        let (sql, vars) =
            build_select_edges_for_triple_query("entity:trip-a", "knows", "entity:trip-c");
        assert!(
            sql.contains("in = type::record($in_table, $in_key)"),
            "{sql}"
        );
        assert!(
            sql.contains("out = type::record($out_table, $out_key)"),
            "{sql}"
        );
        assert!(!sql.contains("<record>"), "{sql}");
        assert_eq!(vars["relation"], "knows");
        assert_eq!(vars["out_key"], "trip-c");
    }

    #[test]
    fn triple_lookup_falls_back_to_cast_for_unsplit_ids() {
        let (sql, vars) = build_select_edges_for_triple_query("noid", "knows", "entity:trip-c");
        assert!(sql.contains("in = <record> $in_id"), "{sql}");
        assert_eq!(vars["in_id"], "noid");
    }

    #[test]
    fn build_select_active_facts_query_uses_full_bitemporal_visibility() {
        let (sql, vars) = build_select_active_facts_query("2026-05-13T00:00:00Z", 5);

        assert!(sql.starts_with(&format!("SELECT {NONSEMANTIC_FACT_PROJECTION} FROM fact ")));
        assert!(!sql.starts_with("SELECT * FROM fact"));
        assert!(sql.contains("t_valid <= type::datetime($cutoff)"));
        assert!(sql.contains("t_ingested IS NONE OR t_ingested <= type::datetime($cutoff)"));
        assert!(sql.contains(
            "(t_invalid IS NONE OR t_invalid > type::datetime($cutoff) OR t_invalid_ingested > type::datetime($cutoff))"
        ));
        assert!(sql.ends_with("ORDER BY t_valid ASC LIMIT $limit"), "{sql}");
        assert_eq!(vars["cutoff"], "2026-05-13T00:00:00Z");
        assert_eq!(vars["limit"], 5);
    }

    #[test]
    fn source_fact_query_uses_shared_nonsemantic_projection_and_preserves_limit() {
        let cutoff = "2026-05-13T00:00:00Z";
        let (sql, vars) = build_select_active_facts_by_episode_query("episode:source", cutoff, 7);

        assert!(sql.starts_with(&format!("SELECT {NONSEMANTIC_FACT_PROJECTION} FROM fact")));
        assert!(sql.contains("source_episode = $episode_id"));
        assert!(sql.contains("t_invalid_ingested"));
        assert!(sql.ends_with("LIMIT $limit"));
        assert_eq!(vars["episode_id"], "episode:source");
        assert_eq!(vars["cutoff"], cutoff);
        assert_eq!(vars["limit"], 7);
    }

    #[test]
    fn active_fact_existence_query_returns_only_a_bounded_record_id() {
        let cutoff = "2026-05-13T00:00:00Z";
        let (sql, vars) = build_has_active_facts_by_episode_query("episode:source", cutoff);

        assert!(sql.starts_with("SELECT VALUE id FROM fact"));
        assert!(sql.contains("source_episode = $episode_id"));
        assert!(sql.contains("t_invalid_ingested"));
        assert!(sql.ends_with("LIMIT 1"));
        assert_eq!(vars["episode_id"], "episode:source");
        assert_eq!(vars["cutoff"], cutoff);
    }

    #[test]
    fn scan_nonsemantic_facts_query_projects_without_narrowing_the_row_set() {
        let sql = build_scan_nonsemantic_facts_query().to_ascii_lowercase();

        assert!(sql.starts_with("select id, fact_id, fact_type, content, quote, source_episode"));
        assert!(sql.contains("t_invalid"));
        assert!(sql.contains("policy_tags"));
        assert!(!sql.contains("embedding"));
        assert!(!sql.contains(" where "));
        assert!(!sql.contains(" limit "));
    }

    #[test]
    fn decay_candidate_query_preserves_active_visibility_order_and_bindings() {
        let cutoff = "2026-05-13T00:00:00Z";
        let (sql, vars) = build_select_decay_facts_query(cutoff, 37);
        let (active_sql, active_vars) = build_select_active_facts_query(cutoff, 37);

        let projection = sql
            .strip_prefix("SELECT ")
            .and_then(|query| query.split_once(" FROM fact"))
            .map(|(projection, _)| projection);
        assert_eq!(
            projection,
            Some("fact_id, t_valid, t_invalid, confidence, access_count, last_accessed")
        );
        assert_eq!(
            sql.split_once(" FROM fact").map(|(_, remainder)| remainder),
            active_sql
                .split_once(" FROM fact")
                .map(|(_, remainder)| remainder)
        );
        assert_eq!(vars, active_vars);
        assert_eq!(vars["cutoff"], cutoff);
        assert_eq!(vars["limit"], 37);
    }
}
