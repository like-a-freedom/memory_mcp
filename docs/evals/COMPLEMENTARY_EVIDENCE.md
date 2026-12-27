# Does an uncovered query word point to missing evidence?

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
