# Can an earlier owner lookup leave time to verify the destination?

**[Results](#results) · 27 December 2026.** The role helped when the
wording matched. With a paraphrase, the reader missed revisions and
returned stale destinations. Keep the current guidance.

## Registration · 27 December 2026

In the [last experiment](RESPONSIBILITY.md#results) the reader learned
about 16 transfers too late to check a separate destination. Test one
change to the first search. Freeze the rules before the two independent
writers supply one English and one Russian project each. Neither writer
sees the rule, examples from earlier runs or results.

### What the caller can see

Use a structured request for the current destination. Read the project
name, two ordered topic nouns and the list of requested roles directly
from the request. Require the project as the entire first `query`.
Use `overview` and plain space-separated `hints`.

* **Topic** uses the two topic nouns in order.
* **Role** replaces the second noun with the single requested role
  exactly as written. With no role or several, keep the topic request.
* **Page** shares the topic opening. Follow its cursor once or stop.
  This remains the safety and cost reference.

Topic and Role use the same second rule. Look up the project and the
unique visible team as required words with `full` detail, even if a
destination seems clear. Without a unique team, follow that opening's
cursor once or stop. Never guess a team. Keep the snapshot and applied
window. Share identical reads, including the opening if terms coincide.
Alternate which search runs first across projects, layouts, crowding,
write order and wording. Charge each path for every read it uses.

The two wordings differ only in the role term, literal or paraphrased.
A public two-term glossary per project lets the fixed reader understand
the paraphrase. It never expands search terms. An unspecified or
ambiguous role requires abstention, even if a single team is visible.
No team appears in the request. Only the public request and the first
reply can determine the second call. The [register rules](READ_CHOICE.md#public-inputs-and-evidence)
apply, including both exact final source spans. An exception limited
to another role cannot override the requested one.

### Histories and labels

Use 12 layouts per project. Start with a topical assignment and
destination unless specified. Updates omit both topic nouns unless
listed. Separate transfers omit the former team. Vary observation
order as well as reversing the entire write order in a fresh store.

| Layout | Change |
| --- | --- |
| Current | No effective change. |
| Destination | A new destination for the original team. |
| Together | One note transfers the role and names the new destination. |
| Separate | A transfer followed by a separate destination. |
| Early | The separate destination and transfer precede the old assignment. |
| First topic | Both separate updates include only the first topic noun. |
| Second topic | Both include only the second topic noun. |
| Exception | A different role has a newer assignment. Keep the requested role. |
| Missing | The role changes hands without a final destination. |
| Disputed | Two teams tie at the highest revision. |
| Unspecified | No role requested. Include two responsibilities. |
| Ambiguous | Two roles requested for one destination. Include both assignments. |

Include a proposed change, similar name, unrelated responsibility,
withdrawal, pre-window and future records. Add seven topical notes
to a second copy of every layout. Keep all 96 histories, 192 stores
and 384 triples. Group both wordings and write orders by history.
Record actual cursor availability and evidence on each page. The
blocks share layouts. These synthetic tests measure mechanisms,
with [weak labels](../adr/0020-pin-evaluation-corpora-and-label-trust.md)
and no estimate of real-world prevalence. Freeze the material, separate
key and implementation before collection.

### Decision

Apply the [same limits](RESPONSIBILITY.md#decision) on the same 3.5.0
binary. Use four concurrent stores. Stop on changed scope, source,
clock, grant or snapshot, unexpected truncation, incomplete capture,
more than two reads or more than 16,384 compact reply bytes per path.
Report first-page current team, previously missing destination supplied
on read two, verified evidence, displaced links and destinations, both
abstentions, unsupported choices and costs by project and wording.

Compare Role with Topic to isolate the opening change. Also compare
Role with Page. Veto a lost verified answer or a newly unsupported
choice (including changed citations) against either comparator. Require
net gains in verified variants and histories verified in all four
variants against both comparators in each author's block. Against Page
allow up to 35% more calls, 40% more bytes and 35% plus 5 ms more
nearest-rank p95 latency. A pass would justify considering a fresh
client trial. This study has no agent, judge, paid calls, historical
regrading or product changes.

### Checks before collection

The [four projects](owner-first/families.json) and [key](owner-first/answers.json)
were fixed after the search rule. Both Russian authors chose the same
role, navigation, with different synonyms. Keep both. With no role the
two requests are identical repeats. With two roles the wording varies
but neither name enters the query. Retain the original roles for audit.

On a separate integration fixture the exception did not match either
opening. Give the exception note a heading naming both responsibilities
so it can compete. Only the unrelated role holds the newer assignment.
Report actual visibility. This changes neither the key nor the rule.

Require the [original binary digest](RESPONSIBILITY.md#cost-and-verification)
at capture and replay. The SHA-256 of the scheduled inputs, including
the written order, roles, keys and run order, is
`70b91a7699e0a1b4763763c6c4dead62956f1cda22b29e4c4760fefb03102995`.

## Results

**Reject the replacement rule.** Using the role in the first search
verified 56 more answers on balance than either control. It also
turned 16 verified answers from each control into unsupported choices.
The losses depended on wording. Keep the existing recall guidance.

The study used a fixed reader, four synthetic projects and Memory MCP
3.5.0 with embeddings disabled. All 384 matched comparisons finished.
The register specified a unique destination in 256 cases. The other 128
required abstention. Each row below uses the same cases across arms.

| Outcome | Page | Topic | Role |
| --- | ---: | ---: | ---: |
| Current team on first page, out of 288 with a unique team | 128 | 128 | 184 |
| Final destination first seen on read two, out of 256 | 32 | 32 | 104 |
| Both passages visible and cited correctly, out of 256 | 128 | 128 | 184 |
| Unnecessary abstentions, out of 256 | 0 | 0 | 0 |
| Correct abstentions, out of 128 | 64 | 64 | 96 |
| Unsupported choices, out of all 384 | 192 | 192 | 104 |
| Answerable histories verified in all four variants, out of 64 | 32 | 32 | 28 |

The 288 cases with a unique team include 32 without a destination.
In Role, 88 of the 104 newly visible destinations came from a team
lookup. The other 16 came from paging. All paths that exposed both
required passages also yielded the right value and citations.

### Why the gains did not hold

The reader knew the local synonym for each role. Only the user's term
entered the search. With one role specified, both controls verified
64 of 128 answerable cases for each wording.

| Role wording | Current team on page one | Verified destination | Correct abstention | Unsupported choice |
| --- | ---: | ---: | ---: | ---: |
| Same word as the register | 144/144 | 128/128 | 32/32 | 0/160 |
| Paraphrase | 40/144 | 56/128 | 0/32 | 104/160 |

All three methods abstained on the 64 remaining requests with no role
or two roles. Every project showed the same split. The four projects
share layouts and the two Russian projects share a role name. Reversing
write order changed no Role verdict. These counts describe the fixtures.

**The first search mattered.** Compared with Topic, Role gained 72
verified answers. In every gain, only Role found the current team on
the first page. In 56 of those gains the destination arrived on read
two. Against each control, Role gained 28 answers on balance per
author block. In each block it gained two histories that worked in
all four variants and lost four, for a net decline of two.

**The two controls exposed different losses.** Role lost 16 verified
answers against Page and 16 against Topic. Eight losses overlap.
The 24 distinct losses came from 12 histories, each written in both
orders. The reader always selected an outdated value.

* In 16 cases the transfer and destination mentioned only the second
  topic noun. The paraphrase replaced that noun. In the short stores
  both controls found the update on page one. In the crowded stores
  Page found it on page two and Topic looked up the old team instead.
* In eight crowded cases only the destination changed. Topic saw the
  team early and checked its destination. Role spent the second read
  reaching the original team on the next page. It used the old address.

Against Page, Role displaced 16 team links and 16 destinations.
Against Topic it displaced eight links and 16 destinations. Each control
also had 32 unsupported choices that Role converted to correct abstentions.

### What the reader could see

Of the 104 unsupported Role choices, 80 used a superseded team,
16 used a disputed assignment and eight used an old destination for
the right team. All 104 exhausted their opening search. In 48 the
reader then searched for the team in the original assignment. The other
56 used the cursor. No unread page of that opening could have supplied
the correction.

For example, in the short Velunor history with the second topic noun
(`history=12`), the transfer and destination mentioned `cymbal`.
The original clues were `flute cymbal`. With `flute tuning`, the
first search also found Nalmir and the second confirmed Amber Studio.
With `flute calibration`, the reader saw Zorvex and checked that team
again. Both reads missed the change. It returned Cedar Hall.

An additional check after collection paired the **Together** and
**Missing** layouts within each project, crowding level and write
order. The same paraphrased request produced the same visible evidence
on both reads in all 16 pairs, even though one history required a new
destination and the other required abstention. We compared ordered
items, observation dates, flags, continuation availability and other
reply fields, normalizing opaque handles and removing recording and
snapshot times. With the literal role the replies differed in all 16
pairs and both decisions were correct. This check did not change scores.

For a concrete example, compare the Velunor Role rows for histories
4 and 16 with `question=1` and `mirror=False`. Both reads returned
the draft (C) and the original assignment (A), in that order. Both
missed B. In history 4, B named the new team and destination. In
history 16, B named the new team alone. The visible address was stale
in both histories.

The newer exception reached Role on 16 of 32 cases, all with the literal
word. Neither control retrieved it. Role also saw the similar name and
unrelated assignment in 160 cases each. It saw the draft in 328 cases,
compared with 384 for each control.

### Costs and verification

| Per 384 paths | Page | Topic | Role |
| --- | ---: | ---: | ---: |
| Charged reads | 576 | 736 | 728 |
| Total response bytes | 1,050,416 | 1,216,392 | 1,255,003 |
| Largest path in bytes | 4,883 | 4,766 | 5,282 |
| Median latency in ms | 80.86 | 119.92 | 118.42 |
| p95 latency in ms | 93.78 | 141.47 | 132.77 |

Role used 26.4% more reads and 19.5% more bytes than Page. Both
increases stayed within budget. Its p95 exceeded the 131.61 ms limit
by 1.17 ms using unrounded times. Safety and replication each failed
independently of timing.

We paused at the user's request after 116 complete stores. We verified
the saved journal, runner, binary, schedule and every completed session
against the original inputs. The same runner collected the remaining
76 stores separately in batches of four. We preserved the original
journal bytes, offset the resumed store indices by 116 and
checked that every session was unchanged. No partial store contributed.

The first 232 comparisons had p95 latencies of 89.48, 127.16 and
125.87 ms for Page, Topic and Role. The remaining 152 had 101.68,
149.14 and 139.69 ms. The two segments covered different histories.
Timing differences between segments cannot isolate the effect of the pause.

We froze the rule at `faf86eb0`, project data at `c1b0c2a0` and runner
at `0ae3a111`. An independent recount from the original register entries
checked 192 stores, 2,320 write receipts, 576 excluded records, 1,392
timed reads, both citations, all 48 per-request totals and the five
decision criteria. Offline replay reproduced all four exports byte for
byte. The combined private manifest has SHA-256
`4d32cd3399a4f5bfe59e0bed7a755d2e41e2ac18712d1a083d1dc307f2aa7af4`.

This comparison cannot separate the cost of dropping a topic clue
from the effect of paraphrasing the role in every case. Test the latter
with both topic words retained on fresh histories. No client or judge ran.
The [full DolphinBench result](DOLPHINBENCH_FULL_RESULTS.md) remains
317 of 600.

### How to check the results

Use the [per-request totals](owner-first/by-request.csv) to compare
wordings within each project. The [path ledger](owner-first/results.csv)
has one row per arm. Group by history, write order (`mirror`) and
question. The [history counts](owner-first/histories.csv) keep four
variants together. The [decision](owner-first/decision.json) checks
both comparisons within each block.

* In [project order](owner-first/families.json), each consecutive pair
  of projects shares an author. Read [layouts](owner-first/answers.json)
  in file order, short before crowded. History IDs start at zero.
  For a single role, question 0 uses the register term and question 1
  uses the paraphrase. Group ambiguous and unspecified requests
  separately. The first segment ended after history 57.
* `opening` and `second` list notes by rank. A is the earliest eligible
  note by observation date. `updates` gives the letters of change notes.
  In a citation such as `A@8-46`, the offsets count Unicode code points
  from zero and exclude the end.
* `first_team` records the reader's initial choice. `current_opening`
  requires a unique match to the final team. `recovered_destination`
  counts a final destination first seen on the second read. `complete`
  requires both final passages. `verified` also requires the correct
  value and both citations.
* Count changes on Role rows. Unprefixed differences are relative to
  Page. The `vs_topic_` columns compare with Topic. A change of citation
  counts as a new choice even if the answer text matches. Filter for
  either `lost` or `vs_topic_lost` to count distinct losses.
* Calls include only the charged search path. Bytes measure compact
  UTF-8 reply JSON. Time sums the local stdio round trips in microseconds.
  Take the 365th ordered path in each arm for p95. Exclude preparation,
  addressing and grading from those costs.
* The public files let readers check the ordered note labels and
  reconstruct text from the fixtures. The additional comparison of
  reply metadata requires the private journal.

Use the [participant environment](DOLPHINBENCH_P0.md) at `0ae3a111`.
A fresh capture needs the pinned executable and an unused directory.
For an existing capture set `out` to its directory and run only replay.
The private manifest binds the runner, data files, schedule, binary
and journal. Replay checks the recorded binary digest, runner, data files, schedule,
journal and all four exports offline.
Timing may differ on a new run.

```sh
umask 077
root="$PWD"
py="$root/target/dolphin-p0/venv/bin/python"
out="$root/target/owner-first-new"
export PYTHONPATH="$root/target/dolphin-p0/upstream"
export MEMORY_MCP_BINARY="$root/target/debug/memory_mcp"
cd crates/eval-harness/participants/dolphinbench
"$py" -B -m unittest binding.test_owner_first
"$py" -B -m binding.run --owner-first --output "$out" --binary "$MEMORY_MCP_BINARY"
"$py" -B -m binding.run --owner-first --output "$out" --replay
```
