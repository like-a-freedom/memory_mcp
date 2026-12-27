# Does an uncovered query word point to missing evidence?

**[Stopped after the signal check](#results--stop-before-changing-order)
· 27 December 2026.** A new hint word or pair did not reliably
distinguish missing evidence from distractions across projects.
Keep the existing order.

## Registration · 27 December 2026

[Earlier searches](HINT_EXPOSURE.md#what-the-actual-selections-contained)
sometimes selected evidence the agent never saw. Before proposing a
new order, check whether a missing query term or pair can identify a
useful later note among distractors. This is a new, controlled screen
on the existing 3.5.0 stdio server. No product changes, benchmark tasks,
model calls or action grades. Do not rank with a reference key.

### Design

Use six new English and six new Russian projects. Keep the two needed
passages fixed across two public search phrasings. One is a broad
four-word heading. The other names two aspects, two words each.
These are different search terms for the same information need, not
translations or a test of punctuation. The English and Russian
projects share layouts. Do not infer language effects.

* H sends the project followed by the four words as optional hints.
  B requires the project and uses the four words as hints. Keep the
  server's normal word support thresholds. Never relax a required
  name to recover a missing result.
* Compare two observation windows at the same snapshot, [0,32) and
  [0,78) days. Each contains the six focal notes. Use forward and
  reversed writes with the original dates. Keep the [earlier validation
  rules](CROWDED_SOURCES.md#searches-and-attribution), including scope,
  citations, withdrawn records, complete excerpts and cursor bounds.
  Capture all selected pages. No merging of searches or time windows.
* Use the [validated analyzer and score](HINT_SCORING.md#check-the-reconstruction-first--27-december-2026).
  Check every visible order, selection limit and first-page boundary
  before joining labels. Keep preselection misses and matches outside
  the selected 64 separate from the later selected items. The same
  source in different searches is a repeated measurement.

### Signal and comparison

Freeze the feature union of the **first actual page**. Compare each
later primary note in the same selection to this fixed union, never
to earlier pages of the suffix. Use distinct analyzed hint words and
the distinct ordered adjacent pairs credited by the production score.
A required project contributes neither. Include the pair across the
two aspects if the actual query contains it.

The sole signal is at least one uncovered hint word **or** one
uncovered pair. Count the following categories in order, once per
note. Also count words and pairs independently, including overlaps.

1. Adds an uncovered hint word.
2. Adds a pair but no new hint word.
3. Adds neither, but contributes an alphabetic analyzer token of
   length at least two absent from both request and first page.
4. Otherwise repeats the covered vocabulary for this test.

Ignore the project for category 3 in both modes. Exclude numeric
serials. A new word outside the request may be entirely incidental.
The label key identifies required notes separately from old evidence,
foils and routine records. Count every nonrequired later note as a
distractor for this contrast. Report losses before scoring, at 64 and
within the selected pages. This tests identification of sources, not
whether the agent would use them.

### Stop rule

The primary comparison is the two-aspect H request. In each search
with both later required and later nonrequired notes, subtract the
fraction of distractors flagged from the fraction of needed notes
flagged. Average the available window differences within each project
and write order. Count a project as positive only if the difference
is positive in both write orders. Count uninformative projects
separately. Continue only if at least two different projects per
language are positive and the mean of informative project differences
is positive in each language and write order. These are screening
criteria only. The broad heading and B are controls, not replacement
tests. Report all four conditions and do not switch to a different
feature after seeing results.

If the criterion fails, stop before trying a new ordering. If it
passes, require a separate preregistered comparison on independently
authored histories. Neither branch authorizes changing the server.

## Inputs frozen before collection

For each [project](complement/projects.json), the need describes the
reader's goal. Send only the heading (arm 0) or aspects (arm 1) as
specified above. Do not send the need, the [key](complement/key.csv)
or a day selected by the key. Both phrasings use four words after
the project. The sets may overlap. The examples, including register
entries, were written for this diagnostic. They are not independent
validation data.

* Start at 2025-01-01 UTC. Put the six supplied notes at zero-based
  days 2, 7, 12, 17, 22 and 27. Each has a day number in the key
  when required. For a dispute or an unassigned location, complete
  evidence supports withholding a definite answer. Day 2 is a
  previous value except in the two dispute projects.
* For other days index j from zero. Let h1…h4 be the heading words
  and a1…a4 the aspects. Cycle through h1 h2, a1 a2, h3 h4, a3 a4,
  h1 h3 a1 a3, h2 h4 a2 a4, h1 a1, h3 a3 in that order. Write the
  project, a middle dot and that sequence separated by spaces,
  then a period, a space, the [log](complement/logs.json) at j
  modulo 11 for that language and the one-based day in parentheses
  preceded by a space. This creates repeated headings with different
  bodies. The terms in these entries may outnumber those in the
  six focal notes.
* After the 78 days add exclusions on days −1, 85 and 11. Use the
  project, heading, aspects and signed day separated by spaces.
  Retract the last exclusion. Use the [prior serialization and write
  settings](CROWDED_SOURCES.md#inputs). The compact SHA-256 across
  project arrays in file order before reversal is
  `532a941682ee31ff5aa4c75ab4f2877e3aa70430f93bb43ffb36a42dab83ff8e`.
* Number stores from zero by project, forward then reverse. Reverse
  all 81 entries together, keeping the identity of the withdrawn
  record fixed. Use overview in order H0 B0 H1 B1 rotated left by
  store number modulo four. Read the short then wide window. Check
  the real page sizes, bytes and time. Keep every search even if
  no useful later note exists.

### Separate historical exposure check

The register headings could make coverage unusually high. Count the
same signal on the [144 previously reconstructed plain searches](HINT_EXPOSURE.md#before-joining-the-reference-links)
with the original full 3.4.0 histories. Use the saved predictions,
not new server calls. Require the exact archived first-page IDs and
a matching prediction digest. As in the synthetic check, use whole
source token sets to model what the scorer knows, even if a visible
excerpt is shorter. Do not claim a reader saw those tokens.

Count any new hint word, any new pair and their union on the remaining
selected sources. Freeze this count before joining task labels.
For the 64 searches in the graded gap groups, use the same earlier
cutoff and missing fact occurrences as in the plain analysis. Count
flagged later sources linked to a missing occurrence, unlisted items
and items linked only to known facts separately. Count opportunities
once per task and fact across all its searches. Leave the two
unverified per-call tails identified in the [archive cross-check](HINT_EXPOSURE.md#archive-cross-check)
explicit. This is a retrospective check of reach. It cannot change
the synthetic decision, identify the decisive passage or measure a
new action score.

## Archive flags before joining links

The [144 plain searches](complement/archive.csv) matched the frozen
prediction digest and every original opening ID in order. One had
no further source. Among 7,983 later source occurrences in the other
143 searches, 1,386 added a hint word and 224 added an adjacent pair.
Either feature was present in 1,542 occurrences across 93 searches
and 88 tasks. A source may supply both.

Read mask as a **string**, one character per later position in
reconstructed order. The low bit means a new word and the next bit
a new pair. Zero is neither. Retain leading zeroes. Counts use
distinct primary sources per search. A continuation within an already
seen source cannot qualify. This feature ledger has SHA-256
`b0dad9722a6e1ca1cf7df8115560292f847b75fbdfe08bfc3f20b9680fe9ce97`.

## Results · stop before changing order

**Only one project in each language met the directional test.**
The registered minimum was two per language. The averages were
positive, but the result did not repeat across projects. We did not
try reordering, replace a feature or change the search instructions.

### Primary comparison

H1 used optional clues with two aspects. Each project contributed
two widths per write order. All 48 searches had at least one later
required note and at least one later distractor. For a given project,
the two orders had the same mean difference. A positive value means a
larger fraction of needed notes than distractors added a query feature.

| Language | Positive in both orders | Negative in both | Zero in both | Mean difference, forward / reverse |
| --- | --- | --- | --- | ---: |
| English | Havenmere | None | Five others | +1.83 / +1.83 pp |
| Russian | Северянка | Низовье | Four others | +2.80 / +2.80 pp |

The difference was zero in every short H1 search. Across both widths
the signal marked **8/81** later required occurrences and **192/1,579**
distractors. The pooled fractions (9.9% and 12.2%) weight searches by
their different numbers of notes. The registered comparison weights
projects equally. Counting each project and day once instead, 21
different required notes appeared after page one and four were
flagged at least once. Neither calculation supports a new ordering.

Of the 81 later required occurrences, eight added a query word,
none added only a query pair, 72 added vocabulary outside the request
but no missing query feature, and one added neither. Outside words were
also common among distractors (1,159/1,579 in that third category).
For example, the new value of a changed gate number can be important
even when every query word already appeared on page one.

### All conditions

Each row counts 48 searches and 96 required note occurrences. No
matching required note fell outside 64 here. Only eight wide searches
hit the limit. The earlier [crowded panel](CROWDED_SOURCES.md#where-evidence-went-missing)
tested heavier competition. A repeated occurrence here is not a new
project or a separate verified decision.

| Mode | On first page | Later | No match | Later needed flagged | Later distractors flagged | Old flagged / later old |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| H1 · two aspects | 15 | 81 | 0 | 8 / 81 | 192 / 1,579 | 2 / 33 |
| H0 · broad heading | 13 | 79 | 4 | 14 / 79 | 764 / 1,531 | 8 / 30 |
| B1 · project required, two aspects | 30 | 66 | 0 | 4 / 66 | 58 / 1,556 | 2 / 26 |
| B0 · project required, broad heading | 13 | 79 | 4 | 2 / 79 | 92 / 1,519 | 2 / 26 |

Old values form a subset of distractors. B1 had 44 informative
searches. Four already had the required notes on page one. All other
conditions had 48 informative searches each. No control had two
positive projects per language. Visibility of the two notes does
not verify whether they were used together or a dispute was resolved.

### Archived plain searches with missing links

Count source occurrences per search. A source returned in two searches
counts twice here. Count each fact position just once per task.
These are the [same gap groups](HINT_EXPOSURE.md#results-for-plain-hints)
before the first checked tool request. A later source counts as needed
if listed for at least one fact missing across **all** the original
prior reads. A source may cover several facts. An unlisted source may
still be helpful. We assessed no actions.

| Group | Searches | Flagged / needed | Flagged / unlisted | Missing facts | Selected with a listed source | With a flagged source |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 33 failed tasks | 36 | 6 / 15 | 516 / 1,949 | 57 | 21 | 10 |
| 23 passed tasks | 28 | 1 / 21 | 364 / 1,564 | 38 | 28 | 1 |

No later source was linked only to known facts. In the failures, the
six flagged source occurrences covered ten missing facts in six tasks
and every missing fact in three. The full selections could cover every
gap in nine. In passes the signal covered all gaps in one task, versus
16 for the selections. These counts do not measure the effect of
moving an item, which can displace useful evidence.

For 62 of 64 searches the prior replay independently confirmed **which
facts** were reachable somewhere in the selection. It did not confirm
the order of individual unseen sources or their flags. Leaving out the
two calls without this comparison removes one needed occurrence from
each group. The failed subset then has 5/14 flagged needed and 480/1,907
flagged unlisted, reaching seven of the 18 selected missing facts and
all gaps in two tasks. Passes have 1/20 flagged needed and 364/1,509
flagged unlisted, reaching one of 27 and all gaps in one task.

### Cost and verification

Every page carried `partial_matches_only`. The 554 H pages contained
4,038 items. The 534 B pages contained 3,988. All had the partial
match flag. The B searches retained the project term in every match.
A matching term alone does not establish identity. All 12 projects
had informative searches in both orders for every mode.

All 24 isolated stores completed in 140.99 seconds with four workers,
including setup, withdrawals and direct checks. All 192 orders, limits
and first pages agreed with the independent score calculation. During
the partial recount, the exporter initially matched reverse-order
receipts to forward input positions. Reversing that receipt list before
joining by ID resolved the mismatch. No search was repeated or dropped.

| Search scope | Calls | Structured bytes | Median / p95 ms per search |
| --- | ---: | ---: | ---: |
| First page, both widths | 192 | 617,143 | 76.3 / 94.4 |
| All pages, short | 324 | 963,060 | 123.8 / 176.4 |
| All pages, wide | 764 | 2,376,144 | 260.8 / 298.3 |
| All pages combined | 1,088 | 3,339,204 | 210.8 / 288.8 |

The first row is included in the other counts. Sum microseconds across
the selected pages of each search before calculating the median and
nearest-rank p95. The private captures in store order had concatenated
SHA-256 `8d049df41c08f65f8c0b4aee130ec9ba3108e9452931c72d3573abb47b7f45a6`.
The archive check used local files and no new server requests.

### Recount

* [Inputs](complement/inputs.csv) groups days with equal analyzed
  length, five term counts and four ordered pair bits for the given
  form. Terms start with the project. Preserve leading zeroes in the
  bit string. B requires the project and ignores its count and first
  pair bit in the score. Apply the registered width before scoring.
* [Searches](complement/searches.csv) separates pages by a vertical
  bar and days by spaces. Sizes and times use one value per page.
  Beyond lists reconstructed eligible days after 64. Read mask as a
  string over the days after page one. Bits 1 and 2 have the archive
  meanings, bit 4 adds a word outside request and first page. Count
  the first matching category. Check other words by analyzing the
  original input text as well.
* Join the key by project. The [counts](complement/evidence.csv)
  include overlapping word and pair flags. Signal is their union.
  Outside and repeat exclude that union. Compute need_signal/need
  minus other_signal/other only where both denominators are positive.
  Take the mean by project, mode and order before comparing projects.
* For [archive sources](complement/archive-sources.csv) join persona,
  task and order with the plain predictions. Sum sources per search.
  Use [archive tasks](complement/archive-tasks.csv) for distinct
  required fact occurrences. The checked columns repeat the count
  only over calls having the independent per-call comparison. These
  ledgers omit raw histories, queries, source IDs and answers. The
  private archives are needed to reconstruct the feature and fact
  joins from scratch.
