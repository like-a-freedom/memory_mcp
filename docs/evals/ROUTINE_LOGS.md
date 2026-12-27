# Does routine wording displace a matching update?

## Registration · 27 December 2026

In [the crowded search](CROWDED_SOURCES.md#project-outcomes), projects
differed in both subject and how often the routine logs mentioned
the role. Separate two properties of those logs within each project.
This is a new input perturbation on familiar synthetic data. Do not
change the server, queries, date policy, ordering or labels. Do not
test another retrieval policy on this panel.

Reuse the 14 forward stores' wide H and B paths from
[the original ledger](crowded/reads.csv) at `aa080c93`. Reversal did
not change whole-list completeness there. Keep both wordings together.
Make two fresh forward stores per project with the same binary,
write batches of 32 then the remainder, read-only grants after setup,
snapshot checks, observation dates, three exclusions and stopping rules.
Repeat only the changed inputs. For H and B in role order alternate
which mode goes first by store parity. Use wide and the two halves.
Halves only verify membership. Never merge them into the search.
Do not test S because removing a mandatory word from a competing note
would directly remove its eligibility.

### Controls

Use the [original material](CROWDED_SOURCES.md#inputs) and
[vocabulary](crowded/vocabulary.json). Keep all six editorial notes
and three exclusions verbatim. Each variant preserves the number of
words and numbers in every note, measured as Unicode word runs. This
does not assert identical index tokenization.

* V varies only incidental prose. Number the 72 log entries j from
  zero in date order. Replace the sentence after the log number with
  a name at floor(j / 8), verb at (floor(j / 8) + j) modulo 8, object
  at j modulo 8 and the phrase keyed by the remaining word count.
  Join with spaces and end in a period. This makes 72 distinct tails,
  retaining their shared headings, role labels and syntax.
* N leaves the original prose intact. Replace the paired role labels
  with the neutral pair only in logs that contained those labels.
  The project and topic still match. This changes document frequency,
  available word pairs and term coverage together.

The SHA-256 of compact inputs in project order, V then N, using
the same serialization as the original is
`448e2b53109a630ffb67f8cf37e729c99509c98024fcec513cebc28e79c6548c`.

### Decision

Check that the two halves' union is unchanged per path. If membership
changes, report it separately and do not attribute displacement to
ordering alone. Compare complete support at 64 first, then at eight,
with the original search under each mode. Report paired gains and
losses, changed orders, old evidence without a challenge, noise and
cost. Use 8 or 64 notes within the same 2,048 or 16,384 content bytes.
Preserve incomplete attempts, never replace histories.

A change in either direction at 64 in at least two projects with one
in each language warrants further investigation of that factor. Flag
any displacement or new old-only evidence even without replication.
This is a diagnostic threshold, not an adoption criterion. These
related histories cannot qualify a product change. No agent actions,
benchmark inference or paid calls.

## Sensitivity check after the main capture

V left all 64-note sets unchanged. Only Равника changed order at
that depth. Inspection exposed a confound in the original Russian
template “Для печати повестки нужна бумага.” It repeats the topic
бумага for Равника and includes a form of печать for Фаврона.
We keep both in the primary result. As a sensitivity check only,
restore that exact sentence wherever V replaced it in these two
projects. Keep V everywhere else. Run the same four queries and three
windows and compare full orders with the original forward rows.
Report any residual difference. Do not select or drop a project
based on the result.
