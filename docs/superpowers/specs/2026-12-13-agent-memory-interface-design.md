# Agent memory interface and evidence support

The three capabilities, support policy and Q51–Q64 contract decisions were
accepted on 2026-12-13. Candidate implementation completed on 2026-12-14.
[ADR-0090](../../adr/0090-v3-release-boundary.md) makes these tools the v3 default. Production cutover remains separate. No comparative qualification is claimed.

## Contract ownership

[ADR-0085](../../adr/0085-agent-memory-responsibilities.md) assigns
responsibilities. [ADR-0086](../../adr/0086-agent-memory-write-and-read-semantics.md)
defines write visibility and replay. [ADR-0087](../../adr/0087-minimal-agent-memory-interface.md)
defines the three permission boundaries. [ADR-0088](../../adr/0088-agent-reasoning-and-evidence-boundaries.md)
defines model and evidence policy. The external agent owns LLM reasoning.

## Tool contract

Compute values server-side whenever the request, authenticated context or
stored evidence determines them. Ordinary calls require no optional hints.
Validate supplied constraints. Never replace an invalid date with today,
invent missing provenance, or interpret omitted metadata as authorization.
The server owns trust, transaction time, revisions, retrieval strategy,
budgets, visibility checks and continuation state.

### remember

| Input | Meaning |
|---|---|
| `items` | Required array of observations, including for a single write |
| `items[].content` | Required source text, preserved as supplied |
| `items[].interpretation` | Optional interpretation kept distinct from the original |
| `items[].origin` | Optional declaration of user statement, external source, tool observation or agent inference. Missing origin stays unknown unless established independently |
| `items[].source_ref` | Optional external reference, distinct from the server-assigned source ID |
| `items[].observed_at` | Optional time of observation |
| `items[].valid_from` | Optional known start of validity for applicable claims |
| `items[].corrects` | Optional claim ID, subject to authority and scope checks |
| `items[].based_on` | Optional array of accessible public source or claim IDs forming the known basis |
| `items[].identity` | Optional assertion with one nonempty `name` and a nonempty array of distinct `aliases` |
| `idempotency_key` | Optional stable key for replay of the entire request |

Preserve the distinction between omission and an invalid value. A malformed
envelope, unauthorized operation or request-wide limit violation rejects the
whole call. Invalid item content, dates, identity or references reject only
that position after admission. Foreign and nonexistent references return the
same safe error. Resolve references against already committed evidence. A
client cannot supply a public ID for a new record or refer to a future batch
position. Preserve supplied text exactly after checking it is nonblank.

Each of `interpretation` and `source_ref` must fit in 8192 UTF-8 bytes after
JSON escaping, excluding enclosing quotes. Check this per item at runtime.
Both fields repeat on each page. The remaining half of a 32 KiB page must
accommodate reference IDs, source text and response metadata.

Check interpretation against attributable source spans and established
claim relations. Unsupported elaborations stay attributed inferences.
When an interpretation is present, return `interpretation_status` in the
attribution. Mark an exact original or standalone line `verbatim`. Use
`conflicts_with_source` only for an exact match to the opposing quote of a
visible conflict with a different verified quote on this source. Otherwise
use `unverified`. Recompute this on read under current permissions.
Flag known conflict, preserve the original and never let interpretation
supply an independent basis or override a claim. If a valid_from applies
unambiguously to just one assertion, apply it there only. If scope remains
ambiguous, preserve the hint with a warning and leave unresolved starts
unknown. Do not copy one date across a multi-date document.

No client-generated record ID is needed. A server cannot recognize an
ambiguous retry from identical content alone. Preserve the request key if
available. Return ordered `results` with the source ID for stored items and
an index for matching batch outcomes. A rejected item leaves no partial
source. Reject request-wide failures before accepting any item.

### recall

| Input | Meaning |
|---|---|
| `query` | Search text. With `hints`, require the ordinary full match of these terms. |
| `hints` | Topic discovery with optional `query` constraints. Treat every result as a lead. |
| `include_partial` | Optional boolean with `query` only. Request or suppress additions to a nonempty strict selection. Omit for automatic selection. |
| `ids` | Addressed array of source or claim IDs |
| `cursor` | Opaque continuation used alone |
| `detail` | Optional `brief`, `standard` (default), `full` or `overview` |
| `page_size` | Optional integer from 1 to 64, only with `detail: "overview"` |
| `valid_at` | Optional world-time cutoff |
| `known_at` | Optional knowledge-time cutoff |
| `snapshot` | Optional opaque handle for reusing temporal boundaries across reads |
| `window` | Optional range with at least one of `from`, `before` and an optional `axis` of `event`, `observation` or `recording` |

Require exactly one of search, `ids` and `cursor`. Search takes `query`,
`hints` or both. Require nonblank supplied strings totaling at most 4096
UTF-8 bytes. Reject `include_partial` with `hints`. Require a nonempty ID
list for addressed reads. Report unavailable positions
uniformly whether absent or restricted. Apply the same visibility policy to
evidence links, quotes and summaries. A read grant alone permits no change
to domain knowledge.

An omitted valid time defaults to request time even when known_at is set.
An omitted knowledge time selects the latest committed revision. Thus
valid_at alone asks about the world then using evidence available now.
For a strict past view pass both cutoffs. Pin resolved values once and
return effective times with the reusable snapshot. Resolve known_at to the
last committed revision at or before that instant, capped at the captured
head. No qualifying revision means an empty historical view. Preserve
[historical omissions](../../compatibility/TEMPORAL_CONTEXT.md) until
revision-visible replacements pass replay tests. Omit unprovable channels
with partial coverage. Never infer earlier knowledge from migration time.

For observation search, check visible declared names before treating
an initial interrogative as grammar. A simple English or Russian question
ending in `?` can match an answer without the opening question word,
an English auxiliary, a leading English article or a quantity frame
such as `how many`, `how much` or `сколько`. Recognize inflected Russian
question words such as `кому` and `какую`, plus `в` or `на` followed by
`каком`, `какой` or `каких`. Keep the rest of the question intact.
Recognize profile
requests such as `tell me about` with or without a declared identity.
Prefer a more literal name form, then the longest visible name in that
form. A closing quote ends a leading name before any search qualifiers.
Preserve ambiguity. Use the same resolution for continuation. When separate
word matches displace whole names, check further bounded pages under the
same snapshot and access filters. Report `identity_search_limit` if the
candidate budget runs out before selection is complete.
Without a binding, keep the original query if removing the frame would
leave only function words. On an empty selection for an unbound, unquoted
English question, retry without one lower-case interior auxiliary only
if the opening did not already consume one. Preserve the leading term,
negation and literal restrictions and require two distinct search terms.
Accept only full matches of this retry and label them partial for the
original question. Never apply this step to a declared subject.

Use the same full-text analysis for stored observations and query terms.
Stem Russian before ASCII folding and English stemming. For a single
ambiguous consonant-final Russian noun in an unbound search, the index
may also match the complete word as a stem. If no such expansion applies,
a single inflected word may match the corresponding shorter noun. Require
that complete noun in the same matching field before selecting results.
Retain every other term and numeric condition. A declared identity takes precedence. Inflection
matching supplies lexical evidence and cannot establish identity.
A changed selection invalidates continuation through the existing
membership check.

In `query` and `hints`, treat paired prose quotes (`"…"`, `“…”`, `«…»`)
around whole words as delimiters. Require every analyzed term in that
field, including terms outside the pair. A source may use any of these
styles or no quotes. Order, adjacency and repeated occurrences are
optional. Keep a separate field's matching policy. For example, plain
`hints` remain discovery clues alongside a quoted `query`.

Ignore straight quotes in the index predicate only when every pair
encloses a letter or digit and begins and ends at whitespace or a field
boundary after terminal `?`, `!` or `.` removal. Preserve the existing
handling of unmatched and embedded marks. Keep literal guards and the
decision to allow partial matches on the original terms. A quoted
condition following a resolved name applies to either spelling.

Split ASCII, Unicode and nonbreaking hyphens
between letters for full-text matching after identity resolution. Keep
digit-bearing tokens literal, including signs, units and internal separators.
The index can locate alphanumeric parts, but a complete spelling must match
before the selection limit applies. A sentence terminator may follow a value.
An opening bracket or quote can precede a spelling and a closing one
can follow it even beside other text. For example, `type:(HX-4),ready`
contains the complete identifier `HX-4`. Also strip outer Unicode brackets
from input values such as `（HX-4）`. Keep delimiters paired inside a
code. In `（TS-9(4)）` the required spelling is `TS-9(4)`. It excludes
`TS-9(4)0` and `TS-9(4)/B`. Keep the same boundaries for
required terms, optional clues, alias resolution and preview selection.
For pinned multi-word searches, favor full matches that bring all query terms
together in the first 16 words. Apply literal checks within that opening too.
Keep the source dependency tier first and use revision recency within each
focus tier, then stable source order. A single keyword keeps revision order.
The order expresses search relevance. Verify observation and recording times
before drawing conclusions about changes.

For `query` alone an empty strict selection allows descriptive fallback
with any setting of `include_partial`.
When strict matches exist, preserve their order and exclude their IDs from
additions. With `include_partial: false`, keep only the strict selection.
With `true`, fill remaining selection capacity with eligible related sources.
When omitted, supplement only if no strict match covers the indexed terms
in the opening or brings the literal search terms together in a compact
passage. Use the same half-preview span as overview, including the resolved
and alternative spellings. A strict source shorter than or equal to that
span is compact. This is a locality heuristic. Inflected words outside the
opening may fail the literal test. Automatic additions take a prefix of the
explicit expansion with the first related source's descriptor coverage.
Cap it at eight observations and 8,000 Unicode scalars in total before
paging. This cap is independent of the requested detail level. Explicit
expansion can find more even without a `selection_limit` warning.

Apply the same visibility and time boundaries throughout. Preserve the leading topic or resolved
alias, temporal and visibility filters. Exclude stems of both the resolved
name and its searched alias from descriptor counts, including inflections.
Require at least three distinct descriptors before fallback. Ordinary
descriptive matches cover at least two distinct descriptor stems and at
least half the stem set. If neither strict nor ordinary matches are visible,
allow a lead with the topic in the opening, at least two distinct descriptor
stems and at least a quarter of the stem set. Apply the same coverage prefix
and supplementary count and text bounds as above. Never mix these leads with
stronger results, even in an explicit expansion.

Reject relaxation for numeric descriptors, quoted phrases
and the supported English and Russian negation markers. Report `partial_match: true` on each source admitted by
descriptive fallback, including continuations. Omit it on strict matches
and independent ID reads. A match does not prove every descriptor. Check the returned text and attribution.
When every selected observation is a descriptive match, report
`partial_matches_only` and partial coverage across every page of the
selection. A final page of partial matches from a mixed selection does not
qualify. When a page contains a descriptive match, advise checking missing details
separately on the same snapshot and window. Preserve continuation, preview
and selection guidance when applicable.

For an empty query result with no identity binding, suggest refining the
subject and preserving required constraints. An agent checking a proposed
change can look up the earlier rule by subject and stable identifier, then
compare the new value separately on the same snapshot and window. The
server cannot infer which values are proposals. It keeps all literal
constraints in the submitted query. Changing only `include_partial`
on the same snapshot cannot expand an empty search. Keep this guidance
off addressed reads and identity disambiguation responses.
This retrieval policy is independent of evaluation. Pin the binary digest
when comparing results across versions.

With `hints`, discover a related topic even when a new value or detail
was absent from the source. Keep a separate `query` binding, including
literal checks and declared aliases. Without `query`, resolve the leading
subject in `hints` and preserve ambiguity. An unbound topic requires two
distinct analyzed words or one such word alongside an exact alphanumeric
spelling. This spelling must contain a letter and an ASCII digit. A plain
number or date alone cannot supply the second clue. Exclude digit-bearing
tokens before splitting words so fragments of one identifier cannot
qualify a record. When a supplied code matches, count a word shared
with the code only if the source also contains that word or its
inflection outside the matched spellings. This rule also applies with
a required search or a resolved name. Repeated or overlapping codes
still supply at most one clue. With a required search or declared name,
require at least one independent word beyond the binding, excluding both spellings
of the required subject from that count. For insufficient clues,
recognized negations or double quotes use ordinary all-term matching.
Apply the unbound minimum after index analysis as well. If the words
collapse to a single stem with no supporting code, keep all original
literal checks. Once a topic has enough distinct clues, an empty result
ends that search.
Word matching alone cannot establish the scope of a negation.

Restrict sources by the same temporal boundaries, grants, current
withdrawals and dependency rules before computing ranking statistics.
Take up to 512 candidates ordered by direct evidence first, then support,
revision and stable source order. Rank within each evidence tier by BM25
using only that visible pool. Give each distinct ordered pair of adjacent
search words extra weight once per source. Form pairs at their original
positions before deduplicating stems or excluding required words. Both
words must supply independent topical support. A digit-bearing token
separates the words on its two sides. A single explicit sub-year period can favor
observations from that period. Each distinct numeric spelling can also
contribute its share of a single additional vote, using whole tokens and
visible document frequencies. One missing value does not cancel evidence
for the others. Period and numeric support together can add at most one
point when choosing the initial pool. Neither can admit an observation
by itself. An observation date does not establish an event date. Use
`window` for a hard time restriction.

For an empty unbound query or an ordinary selection with only partial
matches, explain how to make a separate discovery read. Keep required
terms in `query`, optional clues in `hints`, and the same snapshot and
window. For an unbound subject also suggest `hints` alone if the caller
considers every term optional. Do not suggest dropping a resolved
subject, relaxing a mixed selection or repeating an existing discovery
request unchanged. For `ambiguous_subject`, ask the caller to confirm
the identity before using attributes. Changing hints cannot resolve
a shared alias in the required query. After resolving ambiguity,
on a discovery miss explain that a caller who
supplied both fields can retry the same `query` without optional hints.
Keep the snapshot and window, and verify every required condition.
Never relax a required term automatically.

Keep the ordinary pinned selection. Cap discovery pages at eight
positions by default. Return partial coverage and `search_hints` on every page, even
on a miss. Mark every selected item `partial_match`. Use the same
continuation and addressed verification rules as other searches.

The server issues any snapshot and continuation handles. A refined query
can reuse the snapshot. A cursor resumes the same selection and parameters.
Neither conveys authority. Recheck access and enforce applicable withdrawal
rules on every read. Do not silently advance a failed continuation.

Return `items` and `coverage`, including an empty array for an empty search.
Disclose meaningful limitations, truncation and continuation when available.
When the search has more eligible sources than its selection capacity,
report `selection_limit` alongside `truncated` on every page. An exact fit,
a shortened text or a conflict budget alone must not trigger it. A cursor
cannot extend the pinned selection. Refine the query or window at the same
snapshot. Date windows alone cannot establish coverage of undated sources.
The per-source limits for brief, standard and full are 300, 1,200 and
8,000 Unicode scalars respectively, subject to byte budgets. `start_index`
and `source_offset` describe the first position and offset on this page.
Count JSON escaping and metadata against the 32 KiB page budget. Charge
preview guidance only on pages that show an excerpt. If the remaining
selection fits on a final page, omit the cursor and its guidance when
sizing that page. Otherwise reserve space for continuation before emitting
text. Keep per-source and shortlist limits in both cases.
Return `next_source_offset` only alongside a cursor. A positive offset
continues the current source, and zero starts the next selection position.
This is a hint, never a request parameter. A cursor can still be invalidated.
For queries and IDs, `overview` preserves selection order and returns up to
300 Unicode scalars per source. An explicit `page_size` replaces
the default position cap for overview, including discovery. Count
unavailable positions. The byte limit can end the page sooner.
The cursor carries the cap across reads. Earlier handles retain
the defaults. An explicitly sized cursor uses a distinct saved
variant. A replica that cannot honor it returns `cursor_invalidated`.
Changing page size cannot change selection, ranking,
access checks, date limits or the number of sources pinned.
IDs return prefixes. Combined searches
prioritize matching required terms. Search previews favor a contiguous
passage containing distinct numeric tokens and then distinct words near each
other. If no term matches the source by spelling, use the same priorities
with English and Russian word stems. Never approximate numbers or codes.
If neither pass finds a match, return the prefix. This fallback only
chooses text within a selected source. It cannot change source selection,
order or eligibility for additional previews. On a shortened overview
item or secondary preview, return `preview_offset` in Unicode scalars
from the original start. Zero marks a clipped prefix. Omit the field
when that source text fits in full. Earlier servers omitted zero even on
a clipped prefix. Keep the page warning for compatibility. The page-level
`source_offset` stays zero. A cursor advances only
to another position. Set `source_preview` and partial coverage when any
returned source text is shortened, even on the last page. Verify selected
IDs with the same snapshot and window using `full` and its text cursors.
An excerpt can omit qualifications or other matching passages.

On the opening `standard` or `full` query page, a split first source can
leave room for excerpts of later hits. Return them in optional
`other_matches` using the overview passage and offset rules. Preserve
attribution and descriptive labels. Set `source_preview` even if one of
these secondary sources happens to fit in full. Allocate space to the
primary item first. Bound the total addition including guidance by 8 KiB
and keep the same 32 KiB page limit. Omit the field when the next preview
cannot fit. Do not advance the cursor past any preview. It continues the
primary text and will still visit the later hits in order. Never add this
field to ID reads, brief reads, overview or continuations. Verify previewed
sources by ID on the same snapshot and window before relying on them.
Preserve attribution and unresolved conflicts at every detail level.
Reserve at most 8 KiB per page for repeated conflict pairs. Bound each
side by the requested detail and one tenth of the serialized page budget
after JSON escaping. Keep both references together. Signal clipped quotes
with `incomplete_citation` and omitted pairs with `truncated`. Bind the cursor
to the full authorized evidence before shortening the rendered page.

Current recall includes migrated observations whose creation revision
is unknown. Indicate `unversioned_sources` and omit unsupported recording
times. Preserve this distinction on refinement and continuation. Explicit
historical boundaries exclude such records under [ADR-0089](../../adr/0089-agent-observation-storage.md#current-reads-after-an-upgrade-from-an-unversioned-store).

All reads omit observation processing metadata per [ADR-0091](../../adr/0091-observation-mentions.md).

### Selection and isolation

Apply the [credential upgrade policy](../../adr/0087-minimal-agent-memory-interface.md#credential-upgrade).
Use separate read, write and withdrawal grants. Withdrawal key issuance
requires an explicit request through the owner session, recent authentication
and an affirmative per-account decision at insertion. A session from before
migration 061 requires a new login. Recheck authorization for
tasks, resources, app actions and replay as well as direct tool calls.
Task access requires both the original actor and the originating grant.
A write-only key can poll its own write. After
a change to the API key binding or OIDC read/write scopes, resubmit the
same arguments with the original retry key to recheck permissions. Other keys on the same account
receive the same response as for an unknown task.

Resolve authority before selection. In local mode use the configured Active
Namespace. In HTTP resolve the authenticated tenant through the registry
and bind its SurrealDB namespace and database. Never accept a tool argument
for tenant, namespace, scope or project. An integration may supply trusted
project context for ranking authorized candidates. Search across projects
within the tenant remains possible. Names shared across projects do not
establish identity. Apply isolation to every lookup, index, cache, task,
receipt, retry key, citation and derived link. Reauthorize replay before
returning prior outcomes. A tenant rebind must never reuse stale state.

Treat `identity` as evidence attributed to its source. Index the assertion
even when no facts are extracted. Apply it only where applicable, authorized
and sufficiently disambiguated. Return accessible binding evidence with an
alias match. Keep conflicting referents separate, disclose ambiguity and
avoid transferring attributes across candidates. Retraction removes the
withdrawn basis from current resolution. Independent evidence may survive.
An invalid identity object rejects its item. A well-formed ambiguous assertion
can be stored with a warning. Manual entity merges remain operator work.

Apply explicit valid constraints ahead of deterministic inference. Reject
invalid combinations. Return effective inferred filters when they affect
selection. If an axis cannot be established, leave the range unapplied,
report partial coverage and identify the ambiguity. Never present those
candidates as verified matches. With a known axis, exclude undated evidence
from confirmed range matches and disclose relevant gaps. No generative
model is needed. Use half-open ranges [from, before), with missing ends
unbounded. Require increasing bounds and RFC 3339 instants with offsets,
normalizing to UTC. Date-only range bounds mean midnight UTC.

Use occurrence evidence for each event, observation time for the witness,
and server commit time for recording. A November decision observed in
December, recorded in January and effective in February demonstrates four
distinct dates. A window restricts evidence within the authorized snapshot.
It cannot reveal January records in a December knowledge view. A validity
start alone establishes no event occurrence.

Reject a snapshot combined with explicit `valid_at` or `known_at`. Allow a
new query, window or addressed read against its pinned temporal boundaries.
A cursor accepts no siblings. Bind handles to caller and storage binding,
and cursors also to the original selection, detail and stable order.
CLI cursors and snapshots survive command exit in the same persistent
store and namespace. Stdio handles last at most for the bound runtime.
Ordinary inserts and enrichment cannot reorder or extend a page sequence.
Recheck access on every page. When withdrawal or access changes make
continuation unsafe, return no page and `cursor_invalidated` with
`retryable: false`. Restart with a fresh authorized read. Use the same
non-disclosing error for expired, foreign or unknown cursors and
`snapshot_invalidated` for unusable snapshots. Historical audit remains
subject to current permissions. A snapshot cannot bypass current withdrawal
policy by pinning a formerly current read.

Store procedures as source text describing conditions, action, observed
outcome and failure cases. Keep proposed explanations separate. Recall
relevant failures beside successes. Prior success conveys no execution
permission. Preserve [the procedure gate](../../adr/0016-agent-memory-lifecycle-integration.md)
for any derived promotion.

### retract

Require an explicit `ids` array and a `reason`. The server records the
withdrawal time. Return `results` per target. An authorized replay returns
`already_retracted` without closing another interval or replacing the
original reason. A withdrawal cannot be targeted by search text.
Require a nonempty list and nonblank reason. Process targets in input order,
each atomically. Duplicate IDs in one call follow the same replay rule.
Withdrawing a source suppresses its contributions without withdrawing another
source. A later source withdrawal still covers the remaining claims after an
individual claim was withdrawn. Never infer a new grant from the result.
Preserve the original reason under concurrent retries. Authorization and
visibility checks apply before revealing whether a target was withdrawn.

### Responses and bounds

Use standard MCP framing and one tool-specific payload. Omit redundant
success wrappers, nulls and unused optional collections. Include `guidance`
only for an actionable next step. Errors use stable `code`, safe `message`,
optional `field` and `retryable` indicating whether an unchanged retry is
appropriate. Preserve per-item errors in partial batches. Never expose
internal queries, traces or private identifiers. When existence is protected,
unavailable and absent targets must be indistinguishable.

An exhausted MCP call window or caller write bucket refuses the whole
agent operation before execution. Return `rate_limited`, `retryable: true`
and no field. Back off and retry with unchanged arguments and the original
idempotency key if supplied. Each submission, including replay, requires
admission. This guarantee does not cover interrupted writes, uncertain
commits or individual item rejections.

Bound item count, source size, total input, addressed IDs, each detail
level, cursor length and lifetime. Set values from measured workloads and
the [existing citation policy](../../adr/0084-bounded-public-explain-citations.md)
before release. Reject oversized writes explicitly. Disclose read omissions
and offer continuation where possible.

### Candidate input validation

The discovery schema describes a well-formed submission. Clients can reject
malformed items locally. On a direct call the server rejects an invalid
envelope before writes and records item-level refusals in order for an
admitted batch. Omit unknown optional values. Explicit null is invalid.
Dates for observed_at, valid_from and both recall cutoffs must be RFC 3339
instants with offsets. Window boundaries also accept UTC calendar dates.
Some JSON Schema validators treat format as annotation only. The server
checks dates independently.

The trial ceiling is 64 batch items, 64 addressed IDs, or 64 entries in each
observation’s `based_on`. Blank or oversized `corrects` and `based_on`
references fail at the item position before visibility lookup. An in-range
inaccessible reference still looks like an unknown one. UTF-8 byte checks run on the
server because JSON Schema counts characters. Limits are 128 bytes per ID,
512 per retry key, 4096 per query or withdrawal reason and 256 KiB per
observation content. The synchronous remember cap applies to reserialized
arguments including JSON escaping. Transport framing has separate limits.
Small writes stay synchronous even with Tasks. A client negotiating
Tasks may exceed the synchronous threshold up to a trial 8 MiB argument
limit. A higher configured synchronous limit still applies. Unsupported
oversize requests fail before reservation. Cancellation stops new items at
item boundaries. Recover committed positions after process loss by submitting
the same batch and retry key again. Local task handles are process-local. HTTP tasks survive disconnects in the
bound tenant namespace. Workers validate current account, key binding and
grants or original OIDC expiry before processing. A revoked credential must
not publish a reusable success.
The workload qualification in item 03.4 must confirm these bounds.

Only runtime checks can establish current grants, reference visibility,
identity uniqueness after normalization, safety of submitted text, valid
window ordering, handle usability and retry-key consistency. An accepted
origin declaration alone proves no authority.

The [historical snapshot rationale](../../adr/0083-revision-bounded-temporal-context.md)
and [source-window failures](../../evals/CODEX_NATIVE_WORKFLOW_2026-12-09.md)
motivate server-managed handles. [MemR³](https://neurips.cc/media/neurips-2026/Slides/149691.pdf)
studies evidence gaps. The exact argument names, defaults, errors and limits
are engineering decisions requiring local compatibility and usability tests.

## Support at read time

For each proposition, evaluate only evidence visible to the caller under
current authorization at the requested knowledge snapshot and valid time.
Apply withdrawal and scope checks before accounting for support. Match
subject, predicate, qualifiers, units and time. A decision to adopt a
database and evidence of its deployment answer different questions.

Group known copies and derived summaries by their common observation.
Preserve links for authorized inspection. Classify relationships as
`dependent`, `independent` or `unknown`. Independent observations require
positive provenance showing separate evidential bases. Distinct IDs, varied
wording and absence of known links are insufficient. Unknown relationships
cannot add corroboration. Do not equate equivalence of claims with common
origin. The initial implementation uses known dependencies only.

A basis is adequate for a proposition only when its visible, attributable
source directly supports that subject, predicate, value, qualifiers and time,
and the source has authority for that kind of assertion under
[the trust policy](../../adr/0075-carry-the-existing-trustclass-on-claims-and-edges.md).
An authenticated user can establish their own stated preference. A deployment
decision alone cannot establish the deployed version. A verified observation
can support what it measured within its stated scope. Declared origin,
a model score, an interpretation or a source ID alone cannot establish this.
Preserve evidence whose adequacy is unknown without counting it as adequate.
Only separately verified acquisition events with distinct evidential bases
can establish independence. Different events quoting one upstream probe
are dependent. Unknown ancestry, cycles or incomplete traversal cannot
establish independence. Mark material traversal gaps as partial.

Apply the first matching rule. Assess support independently of the size
of the rendered excerpt. Material coverage gaps remain visible.

| Condition | Category |
|---|---|
| Applicable evidence leaves a material conflict unresolved | `disputed` |
| At least two adequate, demonstrably independent observations support the same proposition | `corroborated` |
| At least one adequate basis supports it | `supported` |
| No adequate basis established | `unverified` |

Two is the minimum for corroboration by definition. It confers no voting
power. Preserve grounds for each alternative. A single authorized preference
can suffice. Never interpret missing or restricted evidence as disproof.
Do not expose a hidden witness through status, counts, warnings or pagination.
Keep current assessments outside strict historical replay.

### Why these rules

[Evidence Laundering (EMNLP, Tables 1 and 9)](https://aclanthology.org/2026.emnlp-main.509.pdf)
and [Whose Facts Win? (ACL, Figure 8)](https://aclanthology.org/2026.acl-long.1357.pdf)
motivate grouping repeated support. [Conflicting references (ACL, Table 2)](https://aclanthology.org/2026.acl-long.11.pdf)
motivates checking that reasons survive grouping. These studies concern
web or synthetic evidence. The following memory cases test transfer.

| Paired case | Required result |
|---|---|
| One deployment probe, then twenty reports derived from it | No promotion or popularity bonus |
| Two separately verified measurements with identical wording | Corroboration possible despite textual duplication |
| A verified observation and an unattributed copy | Support remains, independence unknown |
| Ten supporting documents and one unresolved applicable counterexample | Disputed with both grounds available |
| A second witness hidden by policy versus no second witness | Same observable support and disclosure |
| Withdraw one of two independent witnesses | Current support falls to the remaining basis, strict prior snapshot preserves its own assessment under current rights |
| Re-extract a source containing a withdrawn budget and an unrelated location | Location survives, withdrawn budget cannot return as active support |

## Wire examples

One observation, immediately readable by the returned source ID.

```json
{"items":[{"content":"Atlas uses PostgreSQL in production.","origin":"tool_observation"}]}
```

```json
{"results":[{"index":0,"id":"source_123","status":"stored"}]}
```

Addressed recall (abridged). A receipt confirms storage. The cited text
remains source material regardless of when it is read.

```json
{"ids":["source_123"]}
```

```json
{"items":[{"id":"source_123","content":"Atlas uses PostgreSQL in production."}],"coverage":"partial","limitations":["unversioned_sources"]}
```

Search with existing claims. In the candidate, search returns a claim in place
of an observation only when one visible assertion preserves its full text
and has a nonblank verbatim quote. Otherwise keep the original observation.
A direct claim ID can select a narrower assertion. Recheck the claim, fact,
source, withdrawal and time boundary on every read. A clipped quote adds
`incomplete_citation`; the public source ID gives access to the original
under current permissions. These examples show selected fields only.

This example assumes the source was separately
verified. Declaring an origin cannot grant trust. The optional label is
present only in the experimental arm.

```json
{"query":"Which database runs in Atlas production?"}
```

```json
{"items":[{"id":"claim_456","content":"Atlas uses PostgreSQL in production.","support":"supported","evidence":[{"source_id":"source_123","quote":"Atlas uses PostgreSQL in production."}]}],"coverage":"complete"}
```

Explicit withdrawal and a per-target receipt.

```json
{"ids":["claim_456"],"reason":"The probe was connected to staging."}
```

```json
{"results":[{"id":"claim_456","status":"retracted"}]}
```

Replay of the same authorized withdrawal.

```json
{"results":[{"id":"claim_456","status":"already_retracted"}]}
```

An explicit alias and a separate procedure observation.

```json
{"items":[{"content":"Observer 47 is Mara Hale.","identity":{"name":"Mara Hale","aliases":["Observer 47"]}},{"content":"Atlas staging rebuild failed while the writer was active. It succeeded after the writer stopped.","interpretation":"Check for active writers before a rebuild."}]}
```

Observation range, refinement and continuation are distinct calls.
The handles below stand for server-issued values.

```json
{"query":"Atlas deployment observations","window":{"from":"2026-11-01","before":"2026-12-01","axis":"observation"}}
```

```json
{"query":"Atlas production database","snapshot":"snapshot_A"}
```

```json
{"cursor":"cursor_B"}
```

An admitted batch with one invalid observation.

```json
{"results":[{"index":0,"id":"source_123","status":"stored"},{"index":1,"status":"rejected","error":{"code":"invalid_timestamp","message":"Use an RFC 3339 instant with offset, for example 2026-12-24T09:00:00Z; a calendar date alone is rejected.","field":"observed_at","retryable":false}}]}
```

## Offline upgrade contract

Both operator binaries provide `agent-upgrade prepare` for stopped embedded stores.
Hold the original locks while creating a protected backup, verifying a restore,
applying any approved grant transition, rehearsing and converting independently.
Verify the reopened manifests and sample current and historical addressed recall
in each binding. Sample only after filtering withdrawn or ineligible sources.
An eligible restricted source must stay inaccessible to a reader without tags.

Require a successful exit and matching `READY` report for automatic offline
readiness. Use `RESUMABLE` for a failed conversion mapping transaction subject
to journal validation. Other failures are `BLOCKED`. Record phase, safe reason,
timings, tenant position and committed progress. No command changes live routing.
See the [upgrade procedure](../../operations/RESTORE_DRILL.md#automatic-offline-preparation)
and [ADR-0089](../../adr/0089-agent-observation-storage.md#offline-readiness-belongs-to-the-upgrade-command).

## Qualification

Follow the [paired comparisons](../../evals/AGENT_MEMORY_RESEARCH_2026-12-13.md#local-validation)
and the decision rule below. The [v3 release decision](../../adr/0090-v3-release-boundary.md)
leaves comparative qualification open.
Measure evidence delivery and correct final actions separately, as motivated
by [UTILMEM (EMNLP)](https://aclanthology.org/2026.emnlp-main.1639.pdf).
Ship a public support label only after its incremental benefit is shown
against the same grouped evidence without labels. No comparison may disable
access control, integrity, historical isolation or withdrawal enforcement.

### Decision rule before the sealed run

[AMemGym (ICLR, Table 2)](https://proceedings.iclr.cc/paper_files/paper/2026/file/0856bc553d3e3b9827e5140d0ad3bf8d-Paper-Conference.pdf)
reports ranking changes under replay. Report replay and agent-managed trials separately.
The [lifecycle ablation (EMNLP, Table 4)](https://aclanthology.org/2026.emnlp-main.260.pdf)
and [consensus ablation (AACL-IJCNLP, Table 8)](https://aclanthology.org/2026.aacl-long.85.pdf)
motivate independent tests of optional components. Pre-register each benefit
and cost ceiling. Keep optional components disabled on inconclusive results.

Follow the [outcome evaluation design](../specs/2026-11-09-agent-memory-outcome-evaluation-design.md)
and [source-grounded gate](../specs/2026-11-29-source-grounded-memory-outcomes-design.md).
Freeze fixtures, acceptable alternative evidence sets, withheld cases,
agent and provider versions, timeouts, resource ceilings and scoring after
a disjoint pilot. Keep the existing inline extract path available to the
baseline. Count actual calls. Do not force a redundant ingest. Compare the
candidate to both deployed and optimized controls. Report capabilities missing
from a control separately from shared tasks. Preserve remote operator and UI
workflows outside the ordinary agent catalog before retiring old endpoints.

1. Require all deterministic protected scenarios to pass on both transports.
   Any isolation, authorization, temporal, provenance, retry, withdrawal or
   data-loss failure blocks release. Include fresh sessions and interrupted
   requests with and without optional services.
2. On shared tasks grade sufficient evidence, correct final action, appropriate
   abstention and reliability separately. Pair by independent history and
   cluster repeated trials within history. Freeze power, strata and simultaneous
   one-sided 95% confidence bounds before holdout. Use a zero loss margin
   for quality against both controls. Require each critical lower bound
   (candidate minus control, higher is better) to reach zero. Report all
   discordant pairs. Use a method valid for sparse or all-tied outcomes.
   A finite sample of ties alone cannot prove population equivalence.
   Pilot the sample size under a plausible gain. If the required precision
   is infeasible, retain the deployed profile and report uncertainty.
3. Require a positive lower bound on the prespecified interaction gain
   (default reduction in repair turns, failed tasks charged the turn limit)
   and compliance with resource ceilings. Report schema and response tokens,
   calls, time to searchable evidence, end-to-end latency and cost separately.
   No improvement claim follows from three advertised names alone.

If inspection via recall fails, first isolate response truncation, missing
evidence and argument errors. Trial a fourth read-only inspection tool only
if the interface itself remains the cause. Repeat the same comparisons.
Keep withdrawal separately approvable in every arm. No automatic relaxation
of quality margins or promotion on inconclusive results.
