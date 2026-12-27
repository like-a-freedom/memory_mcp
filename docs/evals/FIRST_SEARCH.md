# Can the first search preserve corrections and links?

## Registration · 27 December 2026

The [word-overlap study](WORD_OVERLAP.md#what-went-wrong) found missing
corrections and broken links. Can the caller recover evidence using only
words already in the request? Compare two ordinary ranked searches.
Keep the server, retrieval policy and historical grades unchanged.
There are no model calls, edits to applications or semantic judgments.

### Material

An independent author receives a writing brief without the search rule,
previous histories, results or keys. Use 16 new six-note histories in
two blocks of eight. Each block contains an English and a Russian
example of each situation. Keep both paraphrases and both insertion
orders of a history in the same block. Freeze the text and a separate
key before running either block. Never tune between blocks.

The four situations are a replacement of an earlier value, a link from
a role through a named entity to a value, a current value without an
update, and no confirmed answer. Include similar names, wrong scopes
and proposals that never took effect. Assign letters A through F by
observation date. For a replacement require the self-contained correction.
For a link require both passages. Record the entity only supplied by
the binding note separately from clues available in the question. Do
not add the entity to either search. A no-answer history has no positive
coverage denominator.

### One search per arm

Use a fresh disposable Memory MCP 3.5.0 stdio store for each history
and insertion order. Use the regex extractor and disable embeddings.
Write the six notes with observation dates 1–6 February 2025, then
mirror the order in another store without changing dates. Include
three scope controls in each store. One predates the 1 February
observation window, one falls after the 28 February validity cutoff,
and one is retracted. End the window before 1 April. Confirm all nine
receipts and addressed visibility on a new read-only connection.
Exclude this setup from search timing. Fix the snapshot, both clocks
and window across all searches within a store.

Use `recall` with `detail: full` and `hints` only for matching. Supply
the topic alone or the topic, one ASCII space and the verbatim
question. Do not normalize, expand, or drop any words. Pass no labels,
answer keys or source IDs. Use one call per arm with no follow-up.
Alternate which arm runs first by history, paraphrase and insertion
order. Reverse paraphrase order on mirrored writes. Collect sequentially.
Time the stdio call with a monotonic clock in microseconds.

The complete ranked reply must fit one MCP page. Give each caller
the first three records. Each record gets 256 UTF-8 bytes for compact
JSON with a letter, observation date and exact text. Pad short slots
with spaces and use padded nulls for missing records. The request
is common to both arms. Record useful bytes in occupied slots,
request bytes and structured response bytes separately. Stop on any
scope, text, clock, order, receipt, input or byte-budget violation,
including truncation and unexpected continuation. Preserve local raw
evidence for offline validation. Never publish source handles.

Pre-collection clarification after review. Count the compact UTF-8
JSON objects for the tool arguments (`request_bytes`) and returned
`structuredContent` (`reply_bytes`). Exclude JSON-RPC framing,
transport escaping and duplicate text. Only the structured reply
enters the size gate. Flush each verified session to a private journal.
An interrupted run has no final manifest or verdict.

### Decision

At both three records and full depth, report coverage of all required
passages, both directions of change, each necessary passage lost or
gained, a superseded value shown without its correction, and unrelated
matches. Label off-topic and wrong-scope notes independently of prior
values and proposals about the requested fact. Count unrelated records
even for no-answer requests. Summarize exact orders, search bytes,
median and nearest-rank p95 latency. Describe each block and group
outcomes by independent history. A repeated query or mirrored write
checks robustness within the same history.

Consider a client trial only if **both blocks** gain complete visible
support and each gains at least one history with complete support in
all four variants. Reject any newly stale-only result or loss of a
complete case at either depth. Keep the 768-byte evidence allowance.
Across the full panel, allow at most 25% growth in mean structured
reply bytes and at most 25% plus 2 ms growth in p95 call time. These
are screening thresholds for this local experiment. Report every
gate even if a safety condition already failed. This test cannot
establish an improvement in completed actions or full DolphinBench
scores.
