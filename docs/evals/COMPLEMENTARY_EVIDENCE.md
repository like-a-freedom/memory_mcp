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
