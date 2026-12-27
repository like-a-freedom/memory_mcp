# Does ranked recall beat word overlap under the same evidence budget?

**Two more correct decisions in 24 pairs.** The client with ranked
recall made the right change or abstained correctly on 13 histories.
With word overlap it did so on 11. Only two pairs separated the methods.
Both struggled when the current value depended on a correction or a
second message. See [field changes](#field-changes) for the failure
analysis. The [supplement](#recovery-results) completed the 15 missing
judgments. All 24 pairs now have both checks. This diagnostic leaves
the [full DolphinBench result](DOLPHINBENCH_FULL_RESULTS.md) unchanged.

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
both ties, errors, time and token usage. The primary run permits no
substitutions or retries. Keep any [recovery](#separate-http-429-supplement)
in a separate ledger.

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

## Field changes

All 48 Luna decisions were recorded. In the [direct comparison](word-overlap/pairs.csv),
11 pairs passed on both sides, 11 failed on both, two passed only with
ranked recall and none passed only with overlap. No direct pair was
unresolved. The two gains were the night sensor and the glaze shelf.
In both cases the ranked page included the decisive note and the
overlap page did not. Two disagreements give little evidence about
performance on new topics.

| Correct field state | Ranked recall | Word overlap |
| --- | ---: | ---: |
| Single assignment | 5/6 | 4/6 |
| Replacement | 2/6 | 1/6 |
| Two linked messages | 0/6 | 0/6 |
| No assignment, field left alone | 6/6 | 6/6 |
| All | 13/24 | 11/24 |

The [actions](word-overlap/actions.csv) distinguish four incorrect
writes and seven missed writes with ranked recall from seven incorrect
writes and six missed writes with overlap. Each arm saw all necessary
messages on only a subset of the 18 answerable requests. Luna passed
7/7 such requests with ranked recall and 5/6 with overlap. It passed
none of the 23 attempts with incomplete evidence. These are associations
within this panel. The searches can differ in record order and distractors.

### What went wrong

Reviewing the recorded changes against the fixed histories found
**nine stale writes in five histories**. In each, the client saw the old
assignment without its replacement. All four wrong writes with ranked
recall were stale. The overlap arm made five stale writes. The two other
overlap errors were a different session's hall and a formatting error.
For the latter, both links were available and the chosen bench number
was correct. The field required `29` and received `bench 29`. Keep the
literal failure separate from the missing-link diagnosis.

The [search orders](word-overlap/retrieval.csv) distinguish two causes
of missing evidence. For two of the four stale writes with ranked recall,
the correction ranked fourth or fifth. For the other two it never appeared
in the reply. With word overlap four corrections fell below the cutoff
and one was absent. For linked requests the ranked search returned both
notes somewhere in the results in only two of six histories. A larger
page alone could not have exposed the remaining four links. This measures
what a reader could see. Its decision on a larger page remains unknown.

| History | Observed error | Correct value | Affected arm |
| --- | --- | --- | --- |
| Westport parcels | Westport locker Box 12 | Box 31 | Both |
| Estuary soundcheck | 16:00 | 17:15 | Both |
| Bracken volunteers | Elm Court | Fern Steps | Both |
| Quartz local forecasts | Q4 | Q9 | Both |
| Drift matte glazes | S3 | S8 | Overlap |
| Horizon documentary | Three | Five | Overlap |
| Lumen welders | bench 29 | 29 | Overlap |

A blind judge can reasonably accept an explanation for a stale write
given the limited evidence. The direct check still fails. For example,
both Bracken pages showed the original meeting point, both missed the
new one and both explanations passed the support check.

### Original judgments and cost

The [primary ledger](word-overlap/costs.csv) has 96 reservations.
Terra completed 33 judgments and encountered 15 HTTP 429 interruptions
(nine ranked, six overlap). Of the 12 fully judged pairs, seven passed
both combined checks and five failed both. Neither arm had a unique
combined pass. The other 12 pairs lacked a judgment on at least one
side, including both direct gains. Report these as unresolved.

| Phase | Attempts | Input tokens | Output tokens | Median / p95 in seconds |
| --- | ---: | ---: | ---: | ---: |
| Luna, ranked | 24 | 6,071 | 940 | 3.414 / 3.919 |
| Luna, overlap | 24 | 6,225 | 899 | 3.521 / 4.065 |
| Terra, ranked | 15 | 4,100 | 657 | 10.192 / 23.575 |
| Terra, overlap | 18 | 5,035 | 765 | 11.793 / 26.931 |
| Terra HTTP 429, ranked | 9 | Unknown | Unknown | 2.065 / 2.655 |
| Terra HTTP 429, overlap | 6 | Unknown | Unknown | 2.352 / 3.038 |

The primary run recorded **at least 24,692 tokens**. Luna used 14,135.
Terra reported 10,557. Reasoning tokens are already part of output.
The times include CLI interaction and exclude pacing between calls.
There were no timeouts. Dollar cost is unknown.

## Separate HTTP 429 supplement

The operator authorized a separate recovery with at most 40 additional
Terra attempts. Recovery began after all 96 primary slots closed.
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

### Recovery results

**15 of 15 judgments recovered on the first retry.** The
[additional ledger](word-overlap/recovery-costs.csv) used 15 of 40
permitted attempts. The authorization is closed. No Luna decision,
completed Terra judgment or other failure was repeated. An offline
replay and a separate recount verified the original order, identical
prompts and settings, and unchanged primary CSVs. The recovery manifest
at `e7119ef8` had SHA-256
`d4e69d692a981f2ee6f6212ba43bd4ff12a6e5f08988758767169110bca8bcef`.

| Combined outcome | Original pairs | [With recovery](word-overlap/recovery-pairs.csv) |
| --- | ---: | ---: |
| Both passed | 7 | 11 |
| Ranked only | 0 | 2 |
| Overlap only | 0 | 0 |
| Both failed | 5 | 11 |
| Unresolved | 12 | 0 |

Terra found the explanation consistent with the visible records in
47 of 48 decisions, including **all nine stale writes**. Only 24 decisions
matched the required field state. The sole unsupported decision selected
the hall for a different session and already failed the direct check.
Terra saw the same partial evidence as Luna. It could not detect a
correction omitted from that evidence. Keeping the independent field
check prevents plausible explanations from hiding wrong actions.

| Terra retries | Attempts | Input tokens | Output tokens | Median / p95 in seconds |
| --- | ---: | ---: | ---: | ---: |
| Ranked | 9 | 2,440 | 401 | 7.741 / 11.823 |
| Overlap | 6 | 1,698 | 275 | 7.302 / 8.327 |

Recovery added 4,814 tokens. Across the 96 original and 15 supplemental
reservations the CLI reported **at least 29,506 tokens** (25,569 input,
3,937 output). Usage for the original HTTP 429 errors remains unknown.

### Decision

Keep the current server and client guidance. With only two discordant
pairs, a general advantage over word overlap remains uncertain. The
[continuation study](READ_CHOICE.md#results) recovered corrections below
the first page and missed those outside the search. It used new
synthetic records and measured evidence only. A separate
[first-search comparison](FIRST_SEARCH.md#results) on fresh histories
found ten additional complete links when the caller included the
question. No required passage was displaced, but three of four linked
histories depended on how the question was phrased. The change failed
its replication check.
