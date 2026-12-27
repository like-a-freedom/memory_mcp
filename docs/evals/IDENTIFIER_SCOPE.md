# Does an object code hide earlier evidence?

## Registration · 27 December 2026

A code can name the target of an action even if the applicable rule
predates that target. First check whether that pattern is plausible
often enough to warrant new stories. Use the existing 3.4.0 archive,
with no new searches, model calls, action changes or grading. Earlier
[number roles](dolphinbench-2026-12-25/README.md#unlinked-requirements)
are known on a selected subset. This screen measures exposure only.

### Freeze the inventory first

Read only public task wording and actual first successful search inputs
from the 596 completed histories. Verify that each released test is
the exact suffix of the single user turn after the 13-character clock
prefix. Keep four incomplete histories separate. Select the first
successful recall with query or hints in tool order, even if it returned
nothing. Do not select by result content, timing relative to a required
tool, grades or source links. Mark no search explicitly. Freeze the
inventory and its digest before joining any of those labels.

Use conservative written forms, never an entity resolver. Ignore case.
No substitutions, stem matching or inferred ownership.

* A typed reference is a standalone PR, pull request, issue, ticket,
  order, invoice, case, bug, incident, task, item, document or request
  followed by spaces or a colon and an optional number sign and 1–9
  digits. Map pull request to PR. Preserve leading zeroes. A four-digit
  year from 1900 to 2099 without a number sign stays ambiguous.
* A literal code has 2–12 ASCII letters, a hyphen or underscore,
  and 1–9 digits with an optional final ASCII letter. Exclude years
  without an explicit number sign, calendar month prefixes, units and
  currencies. Do not accept substrings inside a longer word, a
  hyphenated code, a decimal, a fraction or a path. Keep punctuation
  such as a final period or parentheses outside the code. Do not equate
  different separators or a typed reference with a literal code.
* Count distinct canonical references. Two or more make the request
  ambiguous. Keep one code plus a competing untyped number sign or
  unrecognized alphanumeric code ambiguous too. Preserve separate
  flags for dates, years, amounts and remaining plain numbers. Ignore
  dates and amounts as codes. Report unsupported formats separately
  from no numeric evidence. This inventory does not cover every ID.
* For a unique reference count full forms in query and hints separately.
  For typed references also count the same digits alone as a weaker
  match if no full form occurs. A different named object with the
  same digits is not that reference. A field presence is not proof
  that the backend required a literal hit. Check boundaries and
  collisions on invented inputs before reading the archive.

### Decision and controls

After freezing, intersect with [early reads](dolphinbench-2026-12-25/reads.csv)
before the first checked request. Verify the opening order and selector.
Use the [graded gaps](scoring/reach.csv) and [opening probes](dolphinbench-2026-12-25/openings.csv).
Include both grades, complete first pages, searches without an optional
gain and cases without an early search. Count the [12 failures beyond
paging](YEAR_AND_CONSTRAINTS.md#starting-groups-and-intersections)
separately. Do not treat other opening opportunities as causal.

For each required fact use all its listed messages. Compare the full
stored text with the same recognizer. An occurrence is missing when
no listed primary source for it was seen across the actual early reads.
Count both absence of the full form and the narrower absence of **any**
standalone digit sequence equal to the numeric part in every listed
text. Check the latter even for dates, amounts and other named objects
to avoid treating an abbreviated code as definite absence. Verify
task and source totals against the prior ledgers before interpreting.

The primary count is **failed tasks among the 119 with incomplete
early evidence**, with a unique request code, its full form in the
opening query, and at least one missing fact whose listed texts lack
even the numeric part. Require at least six such tasks (about 5% of
119) across at least two histories before commissioning new transfer
examples. This is a prioritization threshold, not a significance test.
Report the broader counts, including bare-digit searches, without
substituting them for the primary count. If the threshold fails,
stop this line and prioritize whether apparently unlisted evidence
can explain missing links. Nothing here authorizes changing a target,
relaxing an identifier or treating a source as an applicable rule.
