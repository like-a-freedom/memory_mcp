# Can the caller tell when to read on?

**[Results](#results) · Reject the rule.** Allowing one more read
verified 32 additional answers in 120 comparisons. It also turned eight
abstentions into stale answers. The missing correction was in another
note. Keep the current client guidance.

## Registration · 27 December 2026

The [earlier comparison](SECOND_READ.md#results) found more complete
passages and more distractions under every fixed continuation. A
[second experiment](WORD_OVERLAP.md#what-went-wrong) found plausible
answers with missing corrections. Test a single rule on new histories
before considering any change to the client.

### Public inputs and evidence

Use the [four requests](read-choice/requests.json) frozen at `3c6200c1`.
The reader receives a target, scope, topic hints and a question. Use
synthetic handover notes with free prose and an explicit register
format so an offline reader can check evidence without an LLM. This
tests a client that understands that format. It cannot establish how
well a reader interprets arbitrary prose.

Each entry is a complete bracketed row. For example, a request about
North and winter could use the following two rows.

```text
[North | winter | via | Heron | 3 | final]
[North | Heron | use | Gate 8 | 2 | final]
```

Fields are target, scope or group, relation, group or destination,
positive integer revision and status. Only a complete `final` row for
the exact target and requested scope can bind a group. Require a second
final row for the same target and that exact group. Within each relation
use the highest visible final revision, ignoring drafts. Abstain on
conflicting values at that revision or a missing link. Match trimmed
fields literally. Never combine fields from different rows. Only the
explicit register governs assignments. The two rows may be separated
in a note or in different notes. Reassemble only overlapping or adjacent
ranges from the same source, using Unicode scalar offsets. Retain the
source and exact span for each selected row. A revision is independent
of arrival order.

### One comparison

Start with `query` set to the target, `hints` to the topic and `detail`
set to `overview`. Use the same opening, permissions, clocks and snapshot
for both paths. Compare stopping with this ordered choice.

1. If a cursor leads to another source, follow it even if the opening
   looks complete. Another source may carry a correction.
2. Otherwise stop on a complete visible chain.
3. On an incomplete chain with a text cursor, follow it. On a shortened
   overview without a cursor, open all returned IDs together at
   `detail: full` on the same snapshot.
4. Otherwise ask for the target and the resolved group or, if there
   is no definite group, the target and the requested scope. Use
   `query` alone at full detail on the same snapshot. Keep the original
   target and scope checks when considering new rows.

No labels, expected values, hidden dates, scores or write positions
go into the choice. Only returned IDs and cursors can be echoed. Keep
the opening evidence. Allow two calls and 16,384 UTF-8 bytes of compact
structured responses per path, including metadata. Charge the opening
to both paths. Stop the experiment on refusals, drift, overflow or
unverifiable excerpts. Record actual latency, bytes and calls. An
overview cursor can only lead to another source. Use a separate brief
opening on long-note histories to observe text continuation. Keep that
diagnostic separate from the primary comparison.

### Controls

Use a fresh disposable 3.5.0 stdio store per history, regex extraction,
embeddings off, and a read-only grant after import. Verify all stored
messages with addressed reads outside the comparison. Mirror insertion
order for every case. Hold each matched family together in reporting.

Cross a short or shortened note with the link present in the note, in a
separate record or absent. Include enough visible text to complete the
chain before a long irrelevant tail, and cases with the link outside the
excerpt or missing from the entire source. Include empty openings, a
namesake, a draft, a superseded destination and adjacent unrelated rows
whose terms suggest a false link. Use real offsets and cursors. Report
any planned contrasts the server did not actually produce.

For the stale-value control, make the first eight short results identical
within a group. Vary whether the visible destination is still current,
replaced on the next page or replaced outside the topical search. Keep
the same continuation options with a ninth topical note. Check actual
ordered texts, offsets, preview flags and cursor type before treating a
group as matched. Exclude opaque handles and timestamps from the decision.
Check the hidden correction by a separate diagnostic query for the
target and group. Do not feed that query into the comparison.

### Outcomes and stopping rule

Before capture, freeze the histories, exact decisive passages, negative
passages and the expected final destination or absence separately from
the reader. Measure exposure to the exact decisive passages independently
of citation and selection. Check both citations against the original
source and ranges. Track unsupported selections, abstentions, lost
complete chains and new distractor exposure separately. Compare the
decision to open a source with whether it actually contains the missing
passage. Report empty, incomplete and complete openings, zero and nonzero
excerpt offsets, and cases with and without a continuation.

Reject the policy if it creates **any** new unsupported selection, loses
a verified selection or fails to increase verified selections. A pass
only warrants evaluation on independent material. Report unchanged
errors too. No model calls, released tasks, regrading, client guidance
changes or claims about completed actions.

## Frozen panel

An independent author received the public requests and a format for
writing the notes, without the reader, protocol or outcomes. The
[notes](read-choice/notes.json) are fixed at `ca2ea8e7`. The [values](read-choice/values.json)
and [assembly](../../crates/eval-harness/participants/dolphinbench/read_choice/panel.py)
determine the labels before capture. The 15 layouts per request are
repeated in both insertion orders. This gives 120 primary pairs and
48 separate brief pairs on the six long layouts. The four families
are the independent units.

| Layout | Contents |
|---|---|
| Joined, split, missing × short and long | Two visible rows together, the destination in a separate off-topic note, or no group binding |
| Delayed, delayed with update | The binding follows the background text. A separate note holds a draft or a confirmed correction |
| Suffix | Both rows and the heading follow the background |
| Empty | Both rows appear without the topical heading |
| Crossed, revised | Namesake, draft and unrelated rows accompany either an unbound destination or a fully revised assignment |
| Current, next, outside | Eight short topical notes, a ninth with one topic word and a separate note without topic hints. A correction is absent, in the ninth note or outside the topical set |

Use the separate target and group query for the three pagination
controls only. It tests the availability of the correction, independently
of whether a reader could identify the need to look for one. The
registrations and the analysis use only synthetic data. No result from
these histories will be used to select a new policy for the same cases.

## Separate review controls

Static review during collection identified two missing contrasts. The
original crossed case lacks the requested scope entirely. The original
long notes do not test a shortened overview with a next-source cursor.
Keep the primary panel unchanged. Before collecting any extra responses
register five supplemental layouts per request in both insertion orders.

- In one note, bind the requested scope to a second group and an
  unrelated scope to the group with a destination. Include the latter
  destination. All words are present but no applicable chain exists.
- Cross short versus extended texts with eight versus nine eligible
  sources. Use the same assignment, the seven neutral margin notes,
  and optionally the aside with the first hint. Append the background
  to every topical record for the long variant. Record actual shortening
  and continuation, even if they differ from the intended grid.

These 40 overview pairs are controls only. Use the same policy and
verification rule. Report them separately from the original gates,
counts and timings. No claim about acting on the result follows.

## Results

The rule failed the safety criterion. The total number of unsupported
answers stayed at 16, hiding eight repairs and eight new errors. Every
unsupported answer selected an obsolete destination. The [paired
rows](read-choice/pairs.csv) cover two English and two Russian requests.
Each has 15 layouts and two write orders, plus a separate brief diagnostic.
In the primary comparison each request gained eight verified selections
and introduced two errors. Reversing writes changed only the timing
among the reported measurements.
These are four independent families. The counts describe these layouts
and cannot estimate how often a user will encounter each one.

| First overview → final decision | Verified | Unsupported | Abstained |
|---|---:|---:|---:|
| Verified, 40 | 40 | 0 | 0 |
| Unsupported, 16 | 8 | 8 | 0 |
| Abstained, 64 | 24 | 8 | 32 |
| Total, 120 | **72** | **16** | **32** |

Of the 32 remaining abstentions, 24 had no valid answer and eight
needed a destination in another note. The opening showed both decisive
passages in 40 cases. It was empty in eight and incomplete in 72,
including 16 with a plausible but outdated answer. Whenever both
decisive passages were visible the deterministic reader selected the
correct value and cited both exact spans. This agreement depends on the
register format. No model interpreted prose or took an action here.

### What the second read changed

| Choice from the opening | Pairs | Newly verified | Newly unsupported | Still unsupported |
|---|---:|---:|---:|---:|
| Stop | 32 | 0 | 0 | 0 |
| Query the target with the group or scope | 32 | 16 | 0 | 0 |
| Open the returned sources in full | 32 | 8 | 8 | 0 |
| Follow the next-source cursor | 24 | 8 | 0 | 8 |

Each choice applies to different openings. The table cannot rank the
operations against one another.

**A link can validate an old value.** In 16 of 32 full reads the
opening hid a binding that the source contained. Reading the full text
recovered all 16 bindings. In eight of those cases another note had
already replaced the destination. For example, learning that Claremont
uses the Heron team explains why Bay 14 looks right. A separate final
entry assigns Heron to Bay 22. In the other 16 full reads, eight already
showed the binding and needed a different note, and eight had no
applicable binding anywhere.

**Identical openings can require different decisions.** All eight
matched groups had the same eight ordered short results and the same
kind of cursor across three variants. Paging preserved eight current
answers and fixed all eight with a correction on the next page. It
could not fix any of the eight whose correction fell outside the topic
search. A separate target-and-group query returned the decisive passages
in all 24 cases. This diagnostic used the frozen group and ran after the
comparison. It did not supply evidence to the reader. A [follow-up
on new histories](VISIBLE_BINDING.md#results) used only a visible
binding and missed all 16 transfers of responsibility.

**What else was visible.** All eight empty openings recovered both
passages. Of 48 shortened overviews, 16 already sufficed, including all
eight with nonzero excerpt offsets. The split layouts put the binding
in the topical note and the destination elsewhere. The [follow-up](VISIBLE_BINDING.md#what-the-second-read-changed)
tested the reverse split. Counting even a fragment, the reader saw at least one
distractor on 40 openings and 48 final paths. Additional reads exposed
16 more drafts. Exposure to obsolete values (32), namesakes (16) and
unrelated rows (16) did not change.

**Brief diagnostic.** All 48 long-note openings offered a text cursor.
The reader stopped on eight verified answers and followed 40 cursors.
Verified answers rose from eight to 24. The same eight hidden
corrections produced new unsupported answers. Sixteen cases ended in
abstention. These histories overlap the primary panel.

### Cost

| Opening and path | Calls | Total bytes | Median / p95 bytes | Median / p95 ms |
|---|---:|---:|---:|---:|
| Overview, stop | 120 | 156,008 | 1,200.5 / 2,459 | 69.96 / 89.09 |
| Overview, choose | 208 | 224,988 | 1,873 / 3,108 | 88.23 / 133.95 |
| Brief, stop | 48 | 54,440 | 1,123.5 / 1,273 | 66.37 / 79.70 |
| Brief, choose | 88 | 91,734 | 1,884 / 2,321 | 85.88 / 103.19 |

These are logical costs per arm. Each pair shares one physical opening.
Sum the timed stdio calls per path and take the nearest-rank p95. Exclude
startup, import, addressed verification and diagnostic queries. Up to
six study stores ran concurrently with a local debug build. Separate
integration tests overlapped part of the collection. Use
the times to describe this experiment only. No path exceeded two reads
or 16,384 bytes. There were no paid calls, model tokens or external
actions. The [full benchmark result](DOLPHINBENCH_FULL_RESULTS.md)
remains 317 of 600 on 3.4.0.

### Review controls

The [40 extra pairs](read-choice/controls.csv) are separate from the
decision above. The server produced all four combinations of short or
shortened text and absent or available next-source cursor, eight pairs
each. Both paths verified all 32 answers. With nine eligible sources
the reader followed all 16 cursors without improving a decision. With
eight it stopped even when the text was shortened. On all eight
cross-clause negatives both paths abstained despite seeing every key
word. There were no unsupported selections.

| Path | Calls | Total bytes | Median / p95 bytes | Median / p95 ms |
|---|---:|---:|---:|---:|
| Stop | 40 | 122,544 | 2,407.5 / 6,058 | 67.94 / 86.85 |
| Choose | 64 | 141,222 | 2,953 / 7,291 | 87.95 / 138.79 |

### How to check the results

Group the CSV rows by `target`, `layout`, `order` and `detail`.
Compare the two arms within each group. `in_sources` tracks whether the
returned sources contain both decisive passages anywhere. `complete`
requires both passages on screen. `link_in_sources` and `link_visible`
apply the same distinction to the binding alone. `verified` requires
both the right value and the exact citations. The four negative flags
measure exposure. `new_unsupported` counts newly unsupported decisions,
including a change from one unsupported value to another. Blank
`matched` and `probe_complete` fields mark cases outside the triplets.

The primary collection ran at `7e98b1ec`. It checked the complete
journal at export. A separate validator also checked records during
collection, starting after the first 30 stores. Review moved the checks
before the next read and added explicit server version validation.
The controls ran at `36ef46b2`. We replayed both journals with those
checks. All 456 original and 280 control messages matched addressed
readback. An independent recount from the excerpts confirmed the
outcomes, byte counts and elapsed totals on all 416 paths.

The primary replay added the two binding fields. All existing fields,
including the stricter triplet match, agreed on all 336 original rows.
For an original private capture, preserve its CSV. Copy only
`manifest.json` and `observations.jsonl` into a fresh private directory
and use `--replay` there. Subsequent replay checks the resulting CSV
byte for byte. Journals containing opaque handles stay local.

Use the [Python environment](DOLPHINBENCH_P0.md) and a separately built
Memory MCP 3.5.0 binary. From the repository root, use new output paths
for fresh captures. Only the tests and `--binary` runs need a server.

```sh
umask 077
root="$PWD"
py="$root/target/dolphin-p0/venv/bin/python"
export MEMORY_MCP_BINARY="$root/target/debug/memory_mcp"
cd crates/eval-harness/participants/dolphinbench
"$py" -B -m unittest discover -s read_choice -t .
"$py" -B -m read_choice.run --binary "$MEMORY_MCP_BINARY" --output "$root/target/choice-main"
"$py" -B -m read_choice.run --binary "$MEMORY_MCP_BINARY" --controls-only --output "$root/target/choice-extra"
"$py" -B -m read_choice.run --replay --output "$root/target/choice-main"
"$py" -B -m read_choice.run --replay --output "$root/target/choice-extra"
```

SHA-256 identifies the local inputs to this report. New captures have
different snapshots, handles and timings.

| Input | SHA-256 |
|---|---|
| 3.5.0 executable | `ca5127929bb8cc416754eb17f479ac184fcebb295840d966897e2085c8c894d5` |
| Original journal | `0fe46e244396068eed23cbb787665bba60fa64ae406887f153877919d69be712` |
| Review journal | `c9a2455b2fc3f5cea44e2ba6885eabe8b984fb792f262067c936706e0e76d3d5` |
