# Can a second search find a new team and its destination?

**[Results](#results) · 27 December 2026.** The lookup found every
new team. It lost 16 verified destinations and exceeded two cost
limits. Keep the current guidance. The [next study](OWNER_FIRST.md#results)
tested whether the first search could identify the team in time.

## Registration · 27 December 2026

A [search that required the first team](VISIBLE_BINDING.md#results)
missed all 16 transfers that paging found. Test one change on new
histories. Keep the project mandatory. Put the requested responsibility
and the visible team in plain `hints`. A match on either clue could
recover a change. A third note might name only the new team.

Use the same [register rules](VISIBLE_BINDING.md#material) and server
(Memory MCP 3.5.0). Each path starts with the same real `overview`
reply. Require the project and supply the common topic noun plus the
first of the other two topic nouns in the question.

The control follows the cursor or stops. With a unique team in the opening, the
alternative requests `full` detail for the new search, even if a
destination is already visible. Otherwise it takes the control path.
The caller sees only the request and opening. It cannot consult the
key or either second reply to choose the next read.

### Histories

Two independent writers each supplied one English and one Russian
[project](responsibility/families.json). Neither saw this rule, earlier
examples or outcomes. Each writer forms one block. Freeze the same
12 layouts and [answer key](responsibility/answers.json) for each project.
The key names the final link, final destination entry and expected value.

All labels are `weak` under [ADR-0020](../adr/0020-pin-evaluation-corpora-and-label-trust.md).
The study designer inferred them from the layouts. No human reviewed
the labels. They cannot qualify a release.

Match the highest final revision of each link. A tie between distinct
values or an absent entry requires abstention. Require both exact source
spans in order. Drafts have no authority.

| Layout | Evidence after the original team and destination |
| --- | --- |
| destination-in, destination-out | A revised destination for the same team. |
| transfer-in, transfer-out | A new team and its destination together, without the old team name. |
| split-in, split-out | The new team and its destination in separate notes. The destination note omits the responsibility. |
| simultaneous | One off-topic note revises the old destination and transfers responsibility with a new destination. |
| current | No effective change. |
| conflict | An off-topic note assigns a different destination at the same revision. |
| ambiguous | Two teams tie in the first note. |
| missing | An off-topic transfer gives no destination. |
| reverse | The first note gives only a destination. A separate topical note names the team. |

For `-in`, include the common topic word in each update. Omit
all topic hints for `-out`. Include a topical draft, a similar team
name and another responsibility with a plausible assignment. Retract
a higher revision. Keep both excluded date controls.

Add seven topical notes to one copy of each layout. Group both question wordings
and both write orders for each history. Keep all 96 histories, 192
disposable stores and 384 pairs. Report the **observed** cursor and
page contents, even if a note appears in an unexpected position.
The four projects share templates. Variants are dependent.

### Decision

Apply the [same limits and vetoes](VISIBLE_BINDING.md#costs-and-decision).
Keep the original snapshot, both clocks and the observation window.
Stop on scope drift, unexpected truncation or a path over two reads
or 16,384 compact response bytes. Alternate distinct follow-ups.
Charge shared reads to each side. Run four stores at a time.

Compare verified gains and losses, new unsupported answers (including
changed citations), valid and unnecessary abstentions. Report each
change type by cursor. Distinguish a wrong team from a correct team
whose required destination is absent. Track displaced evidence and
newly visible distractors by source.

Reject any loss or new unsupported answer. Require more verified
answers and more histories verified in all four variants in each block.
Allow increases up to 35% in calls, 40% in bytes and 35% plus 5 ms
in path p95. A pass permits consideration of an independent action
trial only. This study uses no agent or judge. It cannot change a
historical grade or establish a task success rate.

### Checks before collection

Review found that a near name alone might match neither search.
A separate stdio fixture confirmed the miss. Include the literal role
beside the similar name so the note can compete. Report its actual
visibility.

Stop on an incomplete citation in either addressed or
search results. Distinguish a missing or disputed assignment in the
register from a valid assignment missing in the reply. The original
questions, labels, search rule and thresholds stay fixed.

## Results

**Reject the rule.** Optional hints recovered 96 answers and displaced
16 that paging verified. No new unsupported answer appeared. In every
lost case the second search found the new team but missed its destination
in a separate note. The lookup also exceeded both the response size
and p95 limits. Keep the existing client guidance.

| Outcome | Page or stop | Search with role and team |
| --- | ---: | ---: |
| Verified when an answer existed | 160/288 | 240/288 |
| Unnecessary abstention | 0/288 | 48/288 |
| Correct abstention without a unique answer | 32/96 | 96/96 |
| Unsupported choice across all pairs | 192/384 | 0/384 |
| Wrong team when the key named one | 128/352 | 0/352 |
| Correct team, existing destination absent from the reply | 32 | 48 |

The last two rows explain choices and can overlap with the outcomes
above. Of 192 unsupported choices under the control, 96 became verified
answers, 64 became correct abstentions and 32 became unnecessary
abstentions. The other 16 unnecessary abstentions replaced verified
answers. Both paths verified 144 answers. Both correctly withheld 32.

Each block gained 48 verified answers and lost eight. In each block,
the count of histories with four verified variants rose from 20 to 30.
All four projects showed the same changes. They share layouts, so
this agreement tells us little about the frequency of real errors.

### Which evidence reached the reader?

All 192 crowded openings offered a cursor. All 192 short openings ended
on the first page. The control reached every topical update and none of
the updates outside the topic. The table shows verified answers among
16 paired variants per cell. Each cell gives **control / lookup**.

| Change | No cursor | Cursor |
| --- | ---: | ---: |
| Destination, topical | 16 / 16 | 16 / 16 |
| Destination, outside topic | 0 / 16 | 0 / 16 |
| Transfer and destination together, topical | 16 / 16 | 16 / 16 |
| Transfer and destination together, outside topic | 0 / 16 | 0 / 16 |
| Transfer and destination separate, topical | 16 / 16 | 16 / 0 |
| Transfer and destination separate, outside topic | 0 / 0 | 0 / 0 |
| Simultaneous changes | 0 / 16 | 0 / 16 |
| Current assignment | 16 / 16 | 16 / 16 |
| Destination before team | 16 / 16 | 16 / 16 |
| **Total verified out of 144** | **80 / 128** | **80 / 112** |

The other three layouts required abstention. Both arms withheld the
answer on all 32 tied teams. Only the lookup withheld it on the 32
destination conflicts and the 32 transfers without a destination.

**Why the losses occurred.** In [history 9](responsibility/results.csv),
both paths first saw Kestarin. Note I transferred dispatch to Brumwick.
Note J gave Brumwick's destination. The next page contained I and J.

The new search returned I but its clues were dispatch and Kestarin. Neither
clue appeared in J. The reader correctly declined to use the old address.
It had no read left to look up Brumwick.

The same pattern explains all 16 displaced destinations. No required
team link disappeared. In 32 more variants, the separate destination
lay outside both searches. The control chose the old team in those
cases. The lookup identified the new team and withheld the answer.
A missing update and a missing destination call for different tests.

The lookup ran 336 new queries. All reached the end of their results.
Every query also returned the similar name and the unrelated role.
Both paths saw the draft in all 384 pairs. Without a unique team,
the paths shared 32 continuations and stopped together 16 times.
Each arm went first in 80 of the 160 pairs with distinct follow-ups.

### Cost and verification

| Per 384 paths | Page or stop | Search with role and team |
| --- | ---: | ---: |
| Charged calls | 576 | 752 |
| Total response bytes | 1,066,784 | 1,646,938 |
| Median / p95 bytes | 2,861.5 / 4,584 | 4,000 / 5,855 |
| Median / p95 ms | 81.38 / 88.78 | 127.34 / 138.04 |
| Maximum path bytes | 4,968 | 6,012 |

Calls rose 30.6%, within the 35% allowance. Bytes rose 54.4% against
a 40% allowance. The lookup p95 exceeded the 124.86 ms limit.
All paths stayed within the individual call and byte limits.
These local timings include the stdio round trip.

We froze the material and criteria at `374b3b3d` and the reviewed
runner at `acc92e0c`. The 3.5.0 binary had SHA-256
`ca5127929bb8cc416754eb17f479ac184fcebb295840d966897e2085c8c894d5`.
The private manifest had SHA-256
`3622fcbf1894f0073c011cc769d7c9fe332314d93f5df3f523e5e23741b0c4f2`.

An independent recount checked 192 stores, 2,208 write receipts,
576 excluded records, 912 timed reads, both citations, transitions
and all five decision criteria. Offline replay reproduced the three
reports byte for byte. No model or application ran in this comparison.
The [full run](DOLPHINBENCH_FULL_RESULTS.md) remains at 317/600.

### How to check the results

Use the [paths](responsibility/results.csv), [histories](responsibility/histories.csv)
and [decision](responsibility/decision.json). Each project has 12 layouts
in [key order](responsibility/answers.json). Each layout has a short
version and a crowded one, in that order. History numbers start at zero.

Pair rows by history, question and write order. Keep the four variants
together. Count gains, losses and new unsupported selections on lookup
rows only. Use the 365th sorted path total for p95 in each arm.

* `opening` and `second` list notes by rank. A is the first eligible note
  by observation time. `updates` lists all update notes in the layout.
  Intersect these letters with each reply to
  check where an update appeared. Offsets in `A@start-end` count Unicode
  code points from zero. The end is exclusive.
* `bound` marks a unique team in the opening. `team` gives the final
  choice. `wrong_team` requires a different, unique team in the key.
  `needs_destination` means the team is correct but its current entry
  never appeared, even if an obsolete answer did. For a known team
  without a unique current entry, `no_current_destination` covers both
  missing and conflicting assignments. Use `layout` to separate them.
* `displaced_link` and `displaced_destination` mark evidence that
  only the control returned. `new_decoys` lists controls visible only
  on the other path. `topic_exhausted` refers to the original search.
  `lookup_exhausted` applies only to a new query.

Use the [participant environment](DOLPHINBENCH_P0.md) and code at
`acc92e0c`. Keep the raw journal and manifest private. For a new capture,
choose an unused directory. For an existing capture, set `out` to its
path and run only the replay command. Replay checks the input and journal
digests and compares all three reports byte for byte. Timings can vary
on a new capture.

```sh
umask 077
root="$PWD"
py="$root/target/dolphin-p0/venv/bin/python"
out="$root/target/responsibility-new"
export PYTHONPATH="$root/target/dolphin-p0/upstream"
export MEMORY_MCP_BINARY="$root/target/debug/memory_mcp"
cd crates/eval-harness/participants/dolphinbench
"$py" -B -m unittest discover -s binding -t .
"$py" -B -m binding.run --responsibility --output "$out" --binary "$MEMORY_MCP_BINARY"
"$py" -B -m binding.run --responsibility --output "$out" --replay
```
