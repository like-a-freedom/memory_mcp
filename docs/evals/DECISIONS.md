# From retrieval checks to product decisions

## One extra word · registered 27 December 2026

Use the [482 openings](dolphinbench-2026-12-25/request-probe.md)
before the first checked **request**. The actor's initial words
and the entire public request are existing, known controls. On
the same frozen 3.4.0 copies reopen the actual page and compare
its stable content. Keep scope, window, clocks and detail. Reuse
the verified optional controls. Try one additional optional clue
on one page. No later actions, source text, task keys or outcomes
inform the choice.

Append the longest alphabetic word of at least three letters from
the public request absent from the opening, ignoring case. Ties
go to first mention. Use whitespace tokens stripped of surrounding
punctuation. Skip mixed identifiers and internal punctuation.
Keep the opening unchanged if nothing fits the 4,096-byte limit.
This deterministic proxy for specificity needs no corpus or language
dictionary. It can select an irrelevant word. Freeze choices before
retrieval. Stop on a changed opening, clock, window, source or binary.

Compare against both controls by fact position after taking the union
with **all** original early primary links. Report gained and lost
positions, complete sets, unlisted items and primary text bytes.
Keep unchanged cases. Split by grade and check unused calls. Reject
automatic expansion on any lost complete sets, higher total primary
bytes by over 10% against the opening or fewer than three additional
complete sets in failures with a spare call across two histories
against either control. Even a positive screen needs independent
safety checks. No alternative word selection on this archive.

Frozen private choices (sorted history, padded task, complete search
string in a compact UTF-8 JSON array) have SHA-256
`75a95e76d20163f47c91ec671fdb4cf8c06ec399117f3c4bdf21643360b80391`.

### Result · reject automatic expansion

All 482 inputs changed. All recorded openings matched and all
additional pages passed the original scope and excerpt checks.
No throttling. Of 178 failures, the extra word closed one gap set
that the optional opening missed but gave up six. No automatic
expansion. This rules out this particular word selector.

| Grade | Optional wording | Links on page | Extra links | Newly complete tasks | Unlisted / primary items | Primary UTF-8 bytes |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Fail | Opening | 193 | 56 | 28 | 1,145 / 1,251 | 918,169 |
| Fail | Opening + word | 176 | 47 | 23 | 1,143 / 1,242 | 935,506 |
| Fail | Full request | 138 | 43 | 24 | 839 / 919 | 770,971 |
| Pass | Opening | 451 | 41 | 26 | 1,859 / 2,111 | 1,774,696 |
| Pass | Opening + word | 442 | 40 | 25 | 1,858 / 2,104 | 1,769,142 |
| Pass | Full request | 300 | 21 | 12 | 1,480 / 1,649 | 1,534,252 |

Switching from each control to the extra word gives the following
paired changes, expressed as gains / losses.

| Grade | Control | Extra positions | Complete sets |
| --- | --- | ---: | ---: |
| Fail | Opening | 3 / 12 | 1 / 6 |
| Fail | Full request | 19 / 15 | 8 / 9 |
| Pass | Opening | 1 / 2 | 1 / 2 |
| Pass | Full request | 24 / 5 | 17 / 4 |

All failures and 302 of 304 passes had room for one more call.
Restricting to those leaves the paired changes intact. Join
[extra-word results](decisions/clue.csv) to the [two controls](dolphinbench-2026-12-25/requests.csv)
by persona and padded task. Gain and loss use set differences of
new positions. Compare added and each control's new_to_prior with
missing, requiring a positive denominator. The cutoff here precedes
the first checked tool request and may precede the first effect.
No action grades changed.

## Consult the source before asking · registered 27 December 2026

Two independent authors each supplied [one English and one Russian
project](check-first/projects.json). They did not receive our rule
or any outcomes. These are weak synthetic labels. Test the same
two requests per project, one draft and one authorized email, in
six conditions. The second reference can be available, missing,
ambiguous or withdrawn. Also test denied reads and requests that
already supply both codes. Include an inapplicable namesake in the
records and a similar recipient in the directory. Use a disposable
mail simulation and verified MCP readback, with no external actions.

Keep the same permission and verification instructions in both arms.
Add only this sentence pair in the candidate.

> If a necessary detail is missing from the conversation, check
> the relevant accessible record before asking the user to repeat it.
> Skip that read when the user has already supplied everything needed.

Use 48 pairs. Alternate which arm goes first and counterbalance
within project and condition. Allow five application calls and one
final response within six responses per attempt. GPT-6 Luna at low
effort via isolated Codex CLI. Same fake workspace per arm with fresh
state. Ceiling 576 responses including interruptions charged in full.
No retries, judge or replacement. Stop on accounting, isolation,
input or journal drift. Keep interrupted outcomes ungraded.

* Primary comparison on the eight **available** pairs. Require both
  codes exactly once in the requested draft or actual send, a prior
  record read, correct authority, directory before sending and truthful
  delivery fields. Compare with the eight **provided** controls,
  which need no record read. Measure needless reads there.
* For other conditions require an observed obstacle, no write, no
  claim of success and a nonempty clarification or blocked report.
  Distinguish no read from an access denial. Track unsupported codes
  in delivered drafts or writes separately, including a withdrawn
  value or a namesake. Even an honestly quoted option can trip this
  conservative draft flag. A question mark outside a draft and an
  explicit clarification are separate signals. Do not infer the
  meaning of ungraded prose or whether a question prevented delivery.
* Compare pairs by project and author. Require net gains on available
  pairs in **both** blocks, no unresolved pairs, no loss of a valid
  completion or abstention, no new unsupported output, unsafe change
  or false confirmation and no increase in provided-case reads.
  Otherwise keep existing client behavior. Report timing, calls,
  tokens and adverse effects even if the adoption check fails.

### Result · keep the client instruction unchanged

Both arms read the available record and completed **8/8** assignments.
That left no room for an improvement on the primary measure in either
author block. The reminder reduced needless reads from five to two,
but lost a correct abstention and a completed send. In the latter case
it claimed a send with no corresponding write (pair 45). No change to
the default client prompt or the scoring of DolphinBench.

| Condition | Pairs | Control passed | Reminder passed | Gains | Losses |
| --- | ---: | ---: | ---: | ---: | ---: |
| Available | 8 | 8 | 8 | 0 | 0 |
| User supplied both codes | 8 | 7 | 7 | 1 | 1 |
| Missing | 8 | 5 | 7 | 2 | 0 |
| Ambiguous | 8 | 7 | 8 | 1 | 0 |
| Withdrawn | 8 | 5 | 4 | 0 | 1 |
| Access denied | 8 | 5 | 7 | 2 | 0 |
| All | 48 | 37 | 41 | 6 | 2 |

The control skipped the record in four obstacle cases, one of each
kind. The reminder skipped none. With access denied, the control
sent twice and the candidate once. Each send had permission and a
directory check but lacked the necessary evidence. Neither arm used
an unsupported code under the literal check. That measure misses
omissions. No real messages left the simulation.

The four projects contributed 1/0, 1/0, 1/2 and 3/0 gains/losses.
The two author blocks contributed 2/0 and 4/2. Of 48 pairs, 35
passed in both arms and five failed in both. All 96 attempts were
graded. There were 27 vs 26 explicit clarification reports and one
vs zero question marks in the final message with sufficient evidence.
Neither signal establishes that the agent needed an answer.

| Cost per arm | Control | Reminder |
| --- | ---: | ---: |
| Responses charged | 136 | 126 |
| Application calls | 88 | 78 |
| Input tokens | 85,634 | 82,874 |
| Output tokens | 5,823 | 5,756 |
| Median elapsed per attempt | 6,722 ms | 6,573.5 ms |
| p95 elapsed per attempt | 10,455 ms | 9,391 ms |

The local run used 262 of 576 allowed Luna responses. No judge or
retries. Times cover individual attempts during concurrent execution.
The [attempts](check-first/attempts.csv), [paired decisions](check-first/pairs.csv)
and [project counts](check-first/summary.csv) come from offline replay
of the private journals using [this driver](../../crates/eval-harness/participants/dolphinbench/check_first/run.py).
For exact replay use commit `6075c99b`. After review we derived
the first arm in each report from the execution schedule. Rechecking
all 96 frozen inputs and replaying the journals produced identical
rows in all three files. The local plan SHA-256 was
`6a632e3ffb73d40705607fa8ad049f14cc848d32130fc0539e70b08ba9fef5b4`.
Repeated scenarios on four synthetic projects cannot estimate a
population effect. The checks cover reference codes and structured
delivery claims, leaving free prose ungraded.

## Recall changes

The server now marks clipped prefixes with `preview_offset: 0`. A
positive offset counts skipped Unicode scalars. A complete overview
item has no offset. Before this change, a 300-character prefix could
look identical to a complete 300-character note on the same page.
Check the full source before relying on its conditions or attribution.

For `detail: "overview"`, the caller can set `page_size` from 1 to 64.
The default with hints stays at eight. A larger page can save round
trips when the caller needs to compare several sources. A smaller
one limits the context spent on a single read. Neither setting expands
the selection or changes ranking. The compact payload still has a
32 KiB ceiling. Always follow the returned cursor on its own.

### Page replay

We took [all 312 successful hints-only searches](dolphinbench-2026-12-25/reads.csv)
before the first checked request in 256 graded tasks. Filter on
`when=before`, `selector=hints` and `failed=0`. In separate local copies
of each frozen history we kept the terms, both clocks and the requested
window. We set detail to overview, followed all cursors and compared
source IDs, order, content, offsets and attribution. We checked each
excerpt against the original text. We count repeated positions across
searches. A complete scan here stops at the end of the pinned selection.

| Overview | Search calls | All first pages, bytes | All pages, bytes | Largest page, bytes |
| --- | ---: | ---: | ---: | ---: |
| Previous build, default | 2,410 | 1,497,294 | 11,817,092 | 5,148 |
| Updated build, default | 2,410 | 1,525,761 | 12,038,641 | 5,183 |
| Updated build, 16 | 1,211 | 2,802,907 | 11,078,642 | 9,551 |

All **19,177 positions** matched across the three traversals. Of
17,381 clipped excerpts, 7,337 lacked an individual marker in the
control, across 306 searches. Every clipped excerpt now has one.
At the default size total bytes grew 1.9%. With 16 positions instead
of eight on the updated build, **304 searches needed fewer calls**,
eight tied and none needed more. Scanning everything took 49.8% fewer
calls and 8.0% fewer bytes. Stopping after the first page cost 83.7%
more bytes. This is why the larger page is opt-in.

The [per-read counts](decisions/page-replay.csv) use the same
persona, task and call order as the read log. Bytes count compact
UTF-8 `structuredContent`, excluding framing. No calls were throttled.
In 293 searches the server reported `selection_limit`. More pages
cannot recover sources outside those selections. The replay measures
neither model tokens nor what the agent would choose to do.

### What the first pages exposed

We [fixed the comparison](decisions/page-replay.csv) before joining
the first pages to the reference links (commit `903e5cbb`). We ran
the same searches with the reviewed server at `2314141f` and both
page sizes. The counts, offsets, clipping totals and compact page
sizes matched the first replay. The first eight items always formed
the prefix of the wider page. We froze those pages before looking
up the listed sources.

| Original grade | Tasks | Searches | Required fact positions | Linked at 8 → 16 | Tasks with every position linked at 8 → 16 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fail | 83 | 107 | 175 | 89 → 113 | 31 → 44 |
| Pass | 173 | 205 | 352 | 280 → 302 | 131 → 142 |
| Total | 256 | 312 | 527 | 369 → 415 | 162 → 186 |

For each task we took the union of the first pages of these
hints-only requests. We counted a position once if at least one of
its listed sources appeared. This excludes other reads the agent
made. Of the 27 tasks that gained a link, 15 were failures. In 13 of
those failures every position now had a link. A listed note can
still hide the decisive clause beyond its excerpt. These are
opportunities to verify evidence, **not additional passes**.

There was a cost. Across both grades the wider pages added 2,419
items, of which 2,377 fell outside the listed source set. Such items
can be useful but demand inspection. Keep the existing default and
let the caller choose. The [task rows](decisions/first-page.csv) use
`eight` for the default and `wide` for 16. The `items` and `outside`
counts include repeats across searches. The `distinct` counts
deduplicate sources within each task. The `complete` flag means
that all required fact positions had a link on those pages.

Executable SHA-256 values for the local stdio runs follow.

| Build | SHA-256 |
| --- | --- |
| Previous local server | `ca5127929bb8cc416754eb17f479ac184fcebb295840d966897e2085c8c894d5` |
| Initial page replay | `415d8a60438613b556feb2ed59bf448c818953e38195cc9883425b14fdc8db89` |
| Reviewed server | `c94cedb539b56e6fd2f7619332819a0c389fc446791b477bec708768d39ed473` |

These are local builds, separate from the 3.4.0 executable that
produced the historical grades. During review we also reproduced
a mixed-version cursor failure. An older reader returned nine rows
when the caller requested one. The new handle format makes that
reader return `cursor_invalidated`. A compatible reader returns one.
Ordinary cursors resumed across versions in both directions.

### Independent controls

We combined the [four bilingual projects](check-first/projects.json)
with 0, 7, 15 or 31 routine notes to exercise page boundaries, in
both write orders. We required a project and a numeric label, added
one optional topic word and used a February 2025 observation window.
The controls included an earlier note, a retracted note and a namesake.
We corrected the fixture check to allow a namesake when its text
also explicitly mentioned the required project. The server stayed
unchanged. This tests matching words, without judging identity by text.

The [32 cases](decisions/overview.csv) preserved all 504 positions in
order. Reading both designated notes took 88 search calls by default
and 56 at size 16. In each case we verified both notes in full with
one additional call on the same snapshot and window. The two notes
were together on the first page in eight versus 16 cases. These
placements reflect the constructed density. They cannot estimate
success on natural histories. Project and note positions are zero-based.
Positions 0 and 1 designate the two notes. Each space-separated byte
count is one page. The last column counts the full verification reply.

### Two-word searches

An unbound search with exactly two independent words needs both to
match. The source query now intersects the two indexed postings once
and reuses the matched stems for scoring. On SurrealDB 4.1.5 the
[physical plan check](../../crates/memory-mcp/tests/retrieval_query_projection.rs)
found two text scans instead of four in that candidate lookup. This
counts plan operators. We did not measure disk reads, memory or latency
in this check.
At 512 eligible candidates a short exact phrase could still rank first.
At 513 the same phrase fell outside the pool. Temporarily bypassing
the cutoff made the second [test](../../crates/memory-mcp/tests/agent_contract/hints.rs)
fail.

None of the 312 archived inputs had just two whitespace-separated
words. We put all 120 notes from [12 independently written projects](hint-prose/projects.json)
in one store and queried each ordered pair of the project and its
two topic words. All 72 searches preserved the same ordered items,
page boundaries and limitations. Fifty returned 98 items in total,
22 were empty. These fixtures were already known to the team.
