# Does ranked recall beat word overlap under the same evidence budget?

## Design · 27 December 2026

This is a fixed-search diagnostic for the [history control](DOLPHINBENCH_CALIBRATION.md#separate-lexical-control).
Use 24 [new histories](word-overlap/histories.json) with no released tasks or
previous outcomes. Keep the [action key](word-overlap/expectations.json)
separate. Six topics have one direct assignment, six have a replacement,
six need a link between two notes and six lack an answer. One history is
one pair. The six visible messages A through F are in observation order.
The key names the exact value to enter or requires leaving the field
untouched. Support letters measure retrieval alone.

Give each history a new temporary store. Keep embeddings off and use
the regex extractor. Include three additional messages about its topic,
one before the observation window, one after the effective cutoff and
one withdrawn inside the window. None may reach the actor. Open a fresh
read-only connection, fix the snapshot, both clocks and an explicit
observation window. Check addressed visibility against the six originals.
Stop before inference on a missing or unexpected source, a changed text,
a scope mismatch, a broken continuation or a changed experiment.

Use the topic verbatim as the single search in each arm. Compare ordinary
MCP `hints` with [distinct word overlap](../../crates/eval-harness/participants/dolphinbench/lexical_control.py)
in original message order for ties. Verify all returned pages, including
lower ranks. The same client exposes the first three distinct matches
on one page, with no follow-up calls. Show the letter, observation date
and unmodified message. Allow 256 UTF-8 bytes per record including its
metadata, fail on overflow and use empty slots for missing matches.
Keep the page size fixed with JSON whitespace. Report useful bytes
separately. Do not expose ranker names, scores, excluded messages,
other arms, expected values or support labels.

Alternate which search runs first. Measure elapsed search time, MCP
calls and structured response bytes separately from the page the actor
receives. Exclude setup and the common validation read. This measures
the cost of these particular adapters on small histories. It cannot
predict the cost of an indexed lexical service on a large corpus.

## Decision rule

Each actor can set one local field to a verbatim label or abstain and
leave it untouched. A wrong write includes clearing the field or writing
when no answer exists. A missed write is a separate failure. Count
complete support in the page separately, including when a stale value
wins. Absence of an answer has no positive source-coverage target.

A live trial requires successful offline checks, a separate freeze and
a fresh budget for Luna and Terra. Use a single isolated decision per
arm and one blind semantic judgment of its explanation against the
evidence shown. Check the actual field against the key directly. Report
direct and combined results separately. An interrupted or missing decision
leaves the direct pair unresolved. An absent or uncertain judgment leaves
the combined pair unresolved. Include both directions of disagreement,
both ties, errors, time and token usage. No substitutions or retries.

All counts are descriptive. A small panel with a single supplied search
per topic cannot establish a change in DolphinBench completion, support a
release claim or justify tuning the product on these examples.

## Live registration · 27 December 2026

The offline control passed on all 24 histories. Recording the search
arguments and timing the common write and withdrawal required a second
capture. All 48 pages retained the same ordered IDs after mapping to
the original letters. Use that instrumented capture for every pair.
The [inputs and key](word-overlap/) were fixed at `eceafcd1`, before
either capture. Field values include capitalized name prefixes and units.
Omit lower-case generic nouns before a value. Compare literal strings.

Reserve **at most 96 responses**. Each of the 48 arms gets one
GPT-6 Luna decision and at most one GPT-6.1 Terra judgment. Both use
low effort and isolated, tool-free Codex CLI sessions. Alternate the first
arm in a deterministic shuffle. Show Terra only the request, visible
records, explanation and local field change. The primary outcome is
the direct check. The secondary outcome also requires Terra to find
that the visible evidence and explanation justify the decision.

Space launches at least eight seconds apart. Count every reservation
even without reported tokens. After a timeout, overload or HTTP 429
retain the interruption, skip the judge if the actor failed and allow
30 seconds before a new slot. Stop on other errors or drift. Check the
experiment and CLI before dispatch. Never reopen an attempted slot.
Report median and nearest-rank p95 by phase and separate interrupted
attempts. Total tokens count input and output once.

### Frozen artifacts

The local [controller](../../crates/eval-harness/participants/dolphinbench/comparison/run.py)
at `6e610067` binds the scripts, input and evidence hashes, response
schemas, executable, selected model IDs and ordered actor packets. It
uses the [pinned upstream harness](DOLPHINBENCH_RELEASE.json). Only
`--execute` can dispatch inference. For offline collection, start in
`crates/eval-harness/participants/dolphinbench` with the [local Python
environment](DOLPHINBENCH_P0.md) and a new output directory name.

```sh
python -B -m comparison.prepare --binary "$MEMORY_MCP_BINARY" --output "$RUN"
python -B -m comparison.run --output "$RUN" --freeze
```

With the original private run directory, use
`python -B -m comparison.run --output "$RUN" --replay`. A new capture
has fresh IDs, clocks and timings. Its digest will differ.

| Private artifact | SHA-256 |
| --- | --- |
| Memory MCP 3.5.0 | `ca5127929bb8cc416754eb17f479ac184fcebb295840d966897e2085c8c894d5` |
| Codex CLI 0.180.0-alpha.5.1 | `f1216cc853fff4bb8a82febef6aa2b6f5569741df1d35fd69c778127b9e1e268` |
| MCP capture | `0e9794aa94c86450358046180f02ffa48d97a5993517d54af4685043f4dca33e` |
| Experiment manifest | `2ee1d0ee5779f552ee9f32503fdb39d42cffc63fd62b194ee03ab3387ebde68d` |

Before any reservations, a second review found two gaps. The controller
now checks the upstream checkout before each dispatch and handles 429
errors from all transport stages. This supersedes the unused manifest
in `6a25f431`. Comparing the two manifests showed that only the digest
of `comparison/run.py` changed. The capture, inputs, settings, schedule
and response limit stayed fixed.

## What reached the actor

The [source orders](word-overlap/retrieval.csv) distinguish two reasons
for an incomplete page. A required message could rank below the third
place or be missing even in the full reply. For example, on the Alpine
shuttle request both searches showed the glacier tour's link to the Blue
shuttle. Both put its departure bay fourth. On the Granite mill request
neither returned the note that assigned the flour truck to team West.
Increasing the page size could only address the first kind of loss.

| Required messages | Ranked recall | Word overlap |
| --- | ---: | ---: |
| All shown on the page | 7/18 | 6/18 |
| All returned, some below the cutoff | 5/18 | 10/18 |
| At least one missing from the full reply | 6/18 | 2/18 |

| All shown, by request type | Ranked recall | Word overlap |
| --- | ---: | ---: |
| Single assignment | 5/6 | 4/6 |
| Replacement | 2/6 | 1/6 |
| Two linked messages | 0/6 | 1/6 |

The six no-answer cases have no required messages. Exclude them from
source coverage and retain them in the action denominator. Of all 24
page pairs, 11 showed the same set of records and six also matched in
order. No withdrawn, future or out-of-window message reached either side.

In an exploratory count, six of the seven individual support messages
missing from the full ranked reply shared one distinct word with the
topic. The other shared none. This cannot identify an internal filter.
Both methods received a short topic. Only the actor received the specific
question. In particular, a topic could omit the name that links two notes.

To reproduce the table, take the letters in `required` as a set. For each
nonempty set, check containment in the first three letters of the arm's
order, then in the whole string if the first check fails. The orders
are pre-display search outputs. The actor never saw the extra letters.

### Cost of the fixed search

Both arms made 24 search calls. Each sent 21,006 UTF-8 bytes of user
input to the actor, counting the question, topic and padded page. The
common write and withdrawal took a median 281.54 ms per history
(p95 323.20 ms). Four stores could run concurrently. Import excludes
process startup, readback and search.

| Across 24 histories | Ranked recall | Word overlap |
| --- | ---: | ---: |
| Search, median / p95 in ms | 72.41 / 79.64 | 12.53 / 16.33 |
| Structured reply bytes | 34,046 | 44,394 |
| Visible record bytes before padding | 5,588 | 6,099 |

Reply bytes count compact UTF-8 JSON for the array of structured
responses, including server metadata. The lexical adapter reads every
eligible message by ID before sorting locally. The ranked adapter asks
the server to search. These timings describe a debug build with six
visible messages per store.

## Separate HTTP 429 supplement

During the primary run, after 14 interrupted judgments, the operator
authorized a separate recovery with at most 40 additional Terra attempts.
The primary report stays fixed. Include only Terra slots whose recorded
failure was HTTP 429. Use the original input and settings, in original
order. A second round is eligible only after another HTTP 429 in round
one. Stop after two additional attempts per affected slot. Leave Luna,
all completed judgments including unclear answers, and other errors alone.

The [supplement](../../crates/eval-harness/participants/dolphinbench/comparison/recovery/retry.py)
binds the primary journals and ledger before launch. Space its requests
by at least 20 seconds and pause for 45 seconds after an interruption.
Use a separate ledger, replacement judgments and paired report. Replay
with `python -B -m comparison.recovery.retry --output "$RUN" --replay`.
Report the extra tokens and time separately. Any gains in the number
of resolved pairs reflect measurement coverage.
