# Can the caller tell when to read on?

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
