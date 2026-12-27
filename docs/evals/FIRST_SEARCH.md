# Can the first search preserve corrections and links?

**[Results](#results) · 27 December 2026.** Appending the question
raised visible coverage from 32 to 42 of 48 answerable variants.
The gain depended on phrasing in three of four linked histories.
Keep current guidance.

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

## Results

**Keep the current guidance.** Adding the question recovered both
notes for 10 of 16 linked requests. Only one of the four linked
histories improved under both phrasings and both insertion orders.
The first block failed the replication requirement. We made no change
to the server or client and did not run an agent.

The panel comprised 16 independent synthetic histories. Twelve had an
answer. Four variants per history gave **48 answerable pairs** and 16
no-answer controls. Each search produced one reply, which we scored at
two depths. Neither the variants nor the depths are independent trials.

| Required passages present | Topic | Topic and question | Gained | Lost |
| --- | ---: | ---: | ---: | ---: |
| Visible, first three notes | 32/48 | 42/48 | 10 | 0 |
| Full ranked reply | 32/48 | 42/48 | 10 | 0 |
| Visible in all four variants | 8/12 | 9/12 | 1 | 0 |
| Block one, visible | 16/24 | 20/24 | 4 | 0 |
| Block one, all four variants | 4/6 | 4/6 | 0 | 0 |
| Block two, visible | 16/24 | 22/24 | 6 | 0 |
| Block two, all four variants | 4/6 | 5/6 | 1 | 0 |

Both arms found the correction in all 16 update variants and the
assignment in all 16 current variants. Neither arm showed an old value
without its correction at either depth. There was no opportunity to
improve on these controls. Of the 16 linked cases the topic missed,
six remained incomplete with the question even at full depth.

### Where the second fact disappeared

Each link requires a note assigning a role to a team and another
giving that team's value. The topic found just the role assignment
12 times and neither passage four times. Adding the question supplied
14 missing passages, four assignments and ten values. It displaced
no required passage. All remaining misses lacked the **value** even
in the complete response. Showing more of that response could not
supply it.

| Linked history | Topic | Topic and first wording | Topic and second wording |
| --- | --- | --- | --- |
| Дворовое кино | Role only | Both | Role only |
| Willow Bend paddle day | Role only | Both | Role only |
| Фотоутро | Role only | Both | Both |
| Reedlight bird count | Neither | Role only | Both |

Reversing writes left every ranking unchanged. Repeating the topic
within each store also gave identical orders. In the Willow Bend
example, both questions ask for the safety group's room. Both found
the note assigning safety to Fernet. Only the wording with “safety
team” found the Alder room. The other wording used “safety crew”
and surfaced an unapproved proposal. Several words changed together,
so these results cannot identify a particular matching rule.

The next comparison should keep the opening fixed. Test whether a
second lookup using a team actually named in the visible assignment
recovers a missing value or later correction. Compare against continuing
the existing result when possible. Keep ambiguous and absent bindings
as controls. The measurements here cover evidence only. Their effect
on action quality is unknown. The historical DolphinBench grade stands.

### Distractors and cost

Across all 64 pairs, visible unrelated notes rose from **36 of 112**
returned notes to **58 of 162**. At full depth the counts were 36 of
116 and 60 of 176. Among the 16 no-answer controls, the number of
nonempty searches rose from eight to 16. Visible unrelated notes on
these controls rose from eight to 14. A nonempty reply can contain
only a proposal or a near match. We measured no decisions to act.

| Across 64 calls per arm | Topic | Topic and question |
| --- | ---: | ---: |
| Argument bytes | 12,368 | 16,976 |
| Structured reply bytes | 70,896 | 87,916 |
| Occupied bytes before padding | 12,736 | 18,504 |
| Visible bytes with padding | 49,152 | 49,152 |
| Median call time, ms | 61.441 | 67.419 |
| p95 call time, ms | 68.464 | 79.100 |

**Safety and both cost checks passed.** Structured replies grew by
24.01% against a 25% allowance. The p95 stayed below 87.580 ms. The
request grew by 37.26% and had no separate threshold. Times describe
one sequential local debug run. We used no paid calls.

The registration at `5268793b` preceded the frozen panel at `61616904`.
Pre-run review added checks for truncation, nested references and
immediate budget stops. All 32 stores passed. A separate recount
checked 288 receipts, 96 exclusions, 128 ranked searches, both depths
and all decision criteria. Replay reproduced all four reports byte
for byte. No source handles appear in the public files.

### How to check the results

Use the zero-based history and question positions in the
[public histories](first-search/histories.json). Match each
[search](first-search/searches.csv) on history, wording and mirror.
Letter A always refers to the first dated note, even in a reversed
store. Take the first three letters of each `order` for the visible
view and every letter for full depth. Check whether each nonempty
`required` set in the [key](first-search/key.json) is a subset.
An empty set marks an absent answer. On a link, the key lists the
binding first and the value second. An obsolete letter without its
replacement counts as stale-only.

The [pairs](first-search/pairs.csv) record individual gains and losses.
The [history totals](first-search/histories.csv) group the four
variants at each depth. Robust means complete in all four. Exclude
`absent` from both positive denominators. Recalculate the
[decision](first-search/decision.json) from visible gains by block,
safety at both depths and costs across all calls. The p95 is the 61st
of 64 durations in ascending order.

Collection used `c9a1eba3` and the local debug binary with SHA-256
`ca5127929bb8cc416754eb17f479ac184fcebb295840d966897e2085c8c894d5`.
The original private manifest has SHA-256
`67756ddcd488f1e28e17886e086abf133a9fee47a3c1c5a5f8b1568a85a7f13d`
and includes the journal digest.

Use the [participant environment](DOLPHINBENCH_P0.md) and a separately
built 3.5.0 binary. Run from the repository root with a fresh output
path. For an existing private capture, run only the replay command
after setting the paths. Replay checks the input and journal digests,
recreates missing reports and compares existing ones byte for byte.
Keep `evidence.jsonl` and `manifest.json` local. Fresh timings can vary.

```sh
umask 077
root="$PWD"
py="$root/target/dolphin-p0/venv/bin/python"
out="$root/target/first-search-new"
export PYTHONPATH="$root/target/dolphin-p0/upstream"
export MEMORY_MCP_BINARY="$root/target/debug/memory_mcp"
cd crates/eval-harness/participants/dolphinbench
"$py" -B -m unittest discover -s first_search -t .
"$py" -B -m first_search.run --output "$out" --collect "$MEMORY_MCP_BINARY"
"$py" -B -m first_search.run --output "$out" --replay
```
