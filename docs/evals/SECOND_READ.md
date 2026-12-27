# Which second read supplies a missing condition?

## Registration · 27 December 2026

This local diagnostic uses [six independent requests](second-read/requests.json).
Each names two requirements and an anchor. Freeze these before writing
queries. One author writes the synthetic notes, decisive passages,
obsolete values and wrong targets. A different author writes queries
from the requests alone. Neither sees the other's work. Freeze both
before the first search. No released task, model, answer key or search
score supplies input to either author.

Use the ordinary 3.5.0 stdio server with regex extraction and embeddings
off. Build a disposable store per history. Check exact addressed readback
under a read-only grant outside the comparison. Hold observation scope
fixed. Never use a source handle, hidden date or expected value to find
a passage. Never show labels to the server or search policy.

### Factorial controls

For each request, put the rule and condition together, split them,
replace the second note with an independent restatement, or omit the
condition entirely. Repeat with short and extended prose. Keep a
confusable target and an inapplicable alternative in every history.
Use a regular detail limit of 300 Unicode scalars (`brief`). In the
combined long note place the condition after the supporting prose.
Record actual cursor availability, never infer it from length.
Reverse the order of the two needs on the split histories as a separate
diagnostic. This gives 48 main comparisons and 12 reversals on the
same six requests. These are dependent examples, not population samples.

### Fixed policies

Use one common strict opening for the first need. The next need is
known from the request before reading. Compare stopping immediately,
refining with the required anchor and optional clues for the next need,
a strict paraphrase of the whole request and following the offered
cursor alone. Without a cursor the last policy stops. For a reversal
start with the condition and look for the rule. All search terms come
from the public requests or their paraphrases. Never relax the anchor.
No scoring label determines whether to read, which query to send or
how to filter results. Always include empty and already complete openings.

Each path may receive two replies and at most 16,384 UTF-8 bytes of
compact, unescaped-Unicode `structuredContent` in total, including
metadata and repeated text. Reject the entire experiment on overflow,
refusal, scope drift or unverifiable excerpts. Preserve the opening
snapshot and clocks. Rotate the order of second reads and report
observed bytes and elapsed time. The common opening counts on every path.

### Outcomes fixed in advance

At the cutoff before any action, check the exact annotated passages
against visible Unicode ranges, including previews. Combine contiguous
or overlapping ranges only within the same source. Count each need
once, including equivalent evidence. Report both needs visible,
newly complete evidence, missing conditions, empty openings, and
exposure to wrong targets or inapplicable alternatives. Break out
absent conditions by actual cursor availability. Keep old results in
the evidence set. Never infer a decision from a match. No agent selects
an answer or acts, so wrong actions and abstentions are unmeasured.

An approach worth testing on new tasks should recover more complete
evidence than stopping without newly exposing wrong targets or stale
alternatives. A mixed result warrants a narrower investigation. Do not
change retrieval, prompts or built-in guidance from this diagnostic.

### Additional controls before execution

After freezing the two authors' files, inspection showed that all six
wrong-target notes omit the required anchor. Keep them and add a second
wrong target sharing the anchor, authored without access to queries.
Score both as a wrong-target exposure. Report any visible passage from
either wrong target or the inapplicable alternative, even a fragment.

The whole-request paraphrase changes both the topic and which words
are required. Add a strict search for the next need with the **same**
words as the optional clues, still requiring the anchor. This separates
the choice of words from making them optional. Report all five paths,
including stopping. Do not select or rewrite any query after inspection.

## Sensitivity checks registered during execution

Static review identified two confounders before we inspected outcomes.
Preserve the original arm names and all original responses. In the
[recall contract](../superpowers/specs/2026-12-13-agent-memory-interface-design.md)
`query` can return related text when the strict selection is empty,
even with `include_partial: false`. Consequently `strict` and `whole`
mean **query-only requests** in the raw rows, including the opening.
They cannot by themselves isolate term optionality.

Recount evidence under a strict acceptance rule, ignoring every
`partial_match` item or preview before combining ranges, from either
read. Keep the original calls, bytes, times and returned distractors
for exposure. Separately count any partial results and pages marked
`partial_matches_only`. This measures what a caller could accept under
that rule. It cannot predict how the server might have filled vacated slots.

The original write order puts distractors first. Mirror the entire order
for every history. Add a negative control for split histories in both
orders by replacing just the qualifier with an independently authored,
unrelated detail on the same target, at equal Unicode and UTF-8 length.
Preserve context, queries and limits. Compare like histories by family,
length and order. The original absent histories have one fewer note and
cannot by themselves isolate absence. Keep all supplemental results
separate. Run supplemental stores concurrently for correctness checks
only. Do not pool their times with the serial run.

## Results

**No second read met the safety criterion across the original histories.**
The next page recovered four complete pairs of passages. One of those
four paths also exposed a wrong target and an inapplicable alternative.
Looking up the condition with optional clues recovered ten pairs. Only
one of those ten paths showed neither type of distractor. We kept the
server, client instructions and historical task scores unchanged.

These are six synthetic requests in English and Russian. A path succeeds
at finding evidence when the caller can see both exact passages before
acting. Even a fragment of a wrong target or an inapplicable version
counts as exposure. A path can do both. We measured neither which text
an agent would trust nor whether it would complete a task.

A [follow-up on new histories](READ_CHOICE.md#results) allowed the
caller to choose a second read using only the opening and request.
The rule gained 32 verified answers but introduced eight stale ones.
It failed the safety criterion for that comparison.

### What a second read added

The [primary rows](second-read/results.csv) contain 48 histories with
the rule requested first (`first=base`). Of these, 36 contain both
passages. All 48 openings returned text, seven were already complete
and 41 were incomplete. Each column counts histories. Parentheses show
how many additional histories exposed that category after the opening.

| Policy | Rule | Condition | Both | Wrong target | Inapplicable version |
|---|---:|---:|---:|---:|---:|
| Stop | 33 | 7 | 7 | 22 | 6 |
| Follow cursor if offered | 44 | 11 | 11 (+4) | 23 (+1) | 7 (+1) |
| Paraphrase whole request | 34 | 13 | 12 (+5) | 31 (+9) | 32 (+26) |
| Query condition | 33 | 15 | 13 (+6) | 22 (+0) | 41 (+35) |
| Use condition as hints | 34 | 20 | 17 (+10) | 32 (+10) | 45 (+39) |

The location of the second passage mattered. The table counts complete
pairs, keeping the original opening for each policy.

| History | Cases | Stop | Cursor | Whole | Condition | Hints |
|---|---:|---:|---:|---:|---:|---:|
| Same note | 12 | 5 | 9 | 5 | 5 | 6 |
| Separate notes | 12 | 2 | 2 | 5 | 7 | 6 |
| Independent restatement | 12 | 0 | 0 | 2 | 1 | 5 |
| Missing condition | 12 | 0 | 0 | 0 | 0 | 0 |
| **Separate check** · condition first on the same split histories | 12 | 1 | 1 | 2 | 7 | 7 |

With the rule first, 24 of 24 extended histories offered a cursor.
With the condition first, four of six extended histories did. No
short history did in either direction. The main comparison cannot
separate cursor availability from length. For the
six absent histories with a cursor, the five paths in table order exposed
an inapplicable version in 1, 1, 5, 6 and 6 cases. The counts were the
same without a cursor. Wrong-target counts were 3, 3, 4, 3 and 4 with
a cursor and 3, 3, 5, 3 and 5 without. No empty opening occurred in the
12 condition-first checks either. Empty searches remain untested here.
Missing conditions have no qualifying passage by construction. A zero
in that row says nothing about a caller's ability to abstain.

### What filtering partial matches changed

The first 48 replies included 28 with partial matches. The table sums
pages across paths within a policy, counting the shared opening each
time. The last three columns count histories after excluding marked
items and previews from both replies (`accepted_*` in the CSV).

| Policy | Pages with partials | Pages marked partial-only | Both | Wrong target | Inapplicable version |
|---|---:|---:|---:|---:|---:|
| Stop | 28 | 28 | 4 | 0 | 0 |
| Cursor | 43 | 42 | 8 | 0 | 0 |
| Whole | 69 | 68 | 4 | 0 | 0 |
| Condition | 54 | 54 | 6 | 0 | 15 |
| Hints | 76 | 76 | 4 | 0 | 0 |

Every discovery result from `hints` is partial by contract. Its zero
increment under this filter follows by construction. A query-only match
can still refer to the wrong period, a provisional value or another
scope. In four of the twelve absent histories the condition query still
showed such a version after filtering. A match flag alone cannot verify
applicability.

For example, the [ferry request](second-read/requests.json) needed
the final May departure. In the short history with no answer, the
[returned note](second-read/notes.json) described a **final April**
departure and a **provisional May** plan. Every search word was present
and the server left the item unmarked. Neither sentence supported the
requested departure. This is a useful check for verification before an
action. It does not establish a ranking defect.

### Serial cost

For each of the 48 main comparisons, sum the calls on that path,
including the opening. Durations measure local stdio round trips on a
debug binary. They exclude import, direct verification and model time.
The p95 is the nearest rank. The largest path across the 60 openings
used 3,092 bytes.

| Policy | Calls across 48 paths | Bytes median / p95 | Milliseconds median / p95 |
|---|---:|---:|---:|
| Stop | 48 | 939 / 1,358 | 83.07 / 129.73 |
| Cursor | 72 | 1,246 / 2,377 | 83.95 / 134.46 |
| Whole | 96 | 1,940 / 2,229 | 167.49 / 234.28 |
| Condition | 96 | 1,772 / 2,228 | 161.92 / 223.52 |
| Hints | 96 | 2,009.5 / 2,579 | 146.33 / 213.73 |

### Write order and equal-length controls

The [supplement](second-read/supplement.csv) contains 48 mirrored
histories with the same 12 condition-first checks and 24 matched
negatives. We used four workers on separate stores. The main and
supplemental runs made 268 and 376 search calls respectively, sharing
each opening across policies. Addressed checks verified 216 and 336
stored notes separately.

Reversing the writes changed completeness in three of the 300 matched
paths. All three lost a passage in the same extended split history
about ceramics. The condition query fell from 13 to 12 complete pairs
in the main comparison and from six to five after filtering. With
the condition first, both the rule query and hints fell from seven
to six complete pairs. These are dependent observations. The stores
also had fresh IDs and clocks, so this check cannot attribute each
change to a particular ranking tie.

The matched negative replaces the condition in a split history with
a neutral note. Both write orders had the same counts for the negatives.
The table reports each order separately over **12 rule-first histories
per cell**. The first number uses the original order, the second the
mirror.

| Policy | Both on split | Inapplicable on split | Inapplicable on neutral | Wrong target on neutral |
|---|---:|---:|---:|---:|
| Stop | 2 / 2 | 2 / 2 | 2 / 2 | 6 / 6 |
| Cursor | 2 / 2 | 2 / 2 | 2 / 2 | 6 / 6 |
| Whole | 5 / 5 | 9 / 9 | 10 / 10 | 9 / 9 |
| Condition | 7 / 6 | 9 / 10 | 12 / 12 | 6 / 6 |
| Hints | 6 / 6 | 11 / 11 | 12 / 12 | 9 / 9 |

The replacement preserved cursor availability and rule visibility in
every matched path. In both orders, the condition query still exposed
an inapplicable version after filtering in four of twelve controls.
Matching length and note count therefore left the central safety
concern intact. The neutral notes have different words and meaning.
We cannot estimate a general rate of incorrect actions from these data.

### Reproduction and audit

From the repository root, use a separately built ordinary 3.5.0 stdio
binary and new output directories. This run used Python 3.13.18 and
the local debug build. Neither phase needs an agent or a judge.

```sh
umask 077
probe=crates/eval-harness/participants/dolphinbench/second_read.py
binary=target/debug/memory_mcp
python3.13 -I -B "$probe" --binary "$binary" --output target/second-read-main
python3.13 -I -B "$probe" --binary "$binary" --output target/second-read-controls --supplement
```

The [driver](../../crates/eval-harness/participants/dolphinbench/second_read.py)
at `1cdf0380` captured the original replies. We replayed those replies
offline with the counters in `f79d2da4`. Every original field in all
300 rows matched. That revision also ran the supplement. Each CSV row
identifies a family, layout, length, write order, first need and policy.
The `strict` column value denotes the condition query in the main
comparison and the rule query when the condition came first.

Use `plan.json` for the frozen inputs and `observations.jsonl` for local
responses. Keep source handles and raw replies private. For a recount,
group by opening, count each policy once and compare it with `stop`
on that opening. Treat time, IDs and snapshots as run-specific.
The independent check rebuilt the visible text at its reported offsets
and searched for the literal passages. It also checked the actual queries,
scope, partial flags, costs and full readback. The digests below identify
the original local files.

| SHA-256 | Digest |
|---|---|
| Server | `a109b80d0055e6a757b14d705f1e0956fe1d775d88717445812ed217fd5fb44b` |
| Primary observations | `4fc570b42d2e394bceede9087f3ad8c573d5db0768c118798c66d30d3b8f017f` |
| Supplemental observations | `53a9a535ab3c02d440a916b7e6458e2cb62577185ce74f34405a17442ff7802b` |
