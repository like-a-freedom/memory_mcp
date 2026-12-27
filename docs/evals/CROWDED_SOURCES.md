# Where do linked sources drop out of a crowded search?

## Registration · 27 December 2026

[Earlier searches](RECALL_HINT_DIAGNOSTICS.md#was-the-missing-evidence-on-the-next-page)
lost a second link both below the first page and outside the selection.
Separate those cases when many notes match. Keep the 3.5.0 binary
(`ca5127929bb8cc416754eb17f479ac184fcebb295840d966897e2085c8c894d5`),
embedded storage, regex extraction and embeddings off.
This is a local mechanism check. It uses no DolphinBench tasks, agents,
judges or product changes. All labels are weak.

### Inputs

Use all 14 [new projects](crowded/projects.json). Each has six notes A–F
in observation order. A gives the former assignment. B is a temporary
exception. E concerns a namesake and F discusses terminology. The
[passage key](crowded/support.csv) requires C alone for a joint change
and both C and D elsewhere. In two projects that means recognizing an
unassigned workplace and in two it means recognizing a dispute. Calling
a set complete measures visibility only. Count A without any challenge
letter as unopposed old evidence. Count E, F and the routine logs as
distractions. No key field enters a request.

These are deliberately related templates written for this diagnostic.
Each layout appears once per language. The two versions have different
filler density, so differences cannot be attributed to language. The
role alternatives include broader and narrower expressions. They are
search clues, not guaranteed synonyms.

* Start at midnight UTC on 1 January 2025, day zero. Write one
  user statement per day through day 77. Insert A–F at the zero-based
  start in the project. On every other day i use [pattern](crowded/repetitions.json)
  i modulo four with n = i + 1 and head = project, middle dot and topic
  separated by spaces. Use both roles joined by ` / ` followed by a
  period and space for terms when dense is true or 28 ≤ i < 50.
  Otherwise use the empty string.
* Append observations on days −1, 85 and 40. For these use head,
  period, space, the two-role terms including trailing space, and the
  signed day in decimal without a leading plus. Retract the last one.
  The SHA-256 of all projects' chronological input arrays before
  reversal is `6bba41d211aa5177bef11a6152ba90def8b431d07e201099d97267619970492a`
  using compact UTF-8 JSON with keys origin, observed_at, content, UTC
  timestamps ending in T00:00:00Z and origin user_statement.
* Write the entire sequence forward and backward in separate stores,
  keeping dates fixed. Use [checkpoint](../../crates/eval-harness/participants/dolphinbench/checkpoint.py)
  with write/retract grants then a fresh read-only connection. Pin
  valid time at day 80 and reuse the addressed snapshot in that store.
  Verify texts and exclusions by ID in observation window [0,78).

### Searches and attribution

Join public terms with spaces in the order project, topic, role.
For both supplied roles (0, 1) use overview with H (all as hints),
B (required project, remaining words as hints) and S (all in query,
include_partial false). Require a strict hit before interpreting S.
Rotate H0 B0 S0 H1 B1 S1 by store index starting at zero, forward then
reverse for each project. Preserve tool order within a cursor chain.

For each query exhaust the core six days, [28,50), [0,78), [0,39)
and [39,78) using the same clock and snapshot. These are separate
searches with explicit observation windows. The core window checks
membership only. It never supplies evidence to a comparison. The
halves are a predefined partition of the whole range. Do not select
windows from outcomes. Report actual first pages separately from
fixed prefixes, since S can display more than eight sources.

For each required note report first page, later page, excluded at the
selection bound, or no match. Require membership in the exhausted core
search and a full 64 with selection_limit for a bound exclusion. Require
absence from the core, the smaller unrestricted selection of 22 notes
and its half before calling a missing note a nonmatch. Require every
reported match to be present in its half. Keep contradictory cases
unknown. This localizes an observable selection loss, without asserting
a particular internal rank. There are fewer than 512 notes per store.

### Decision and costs

Choose one comparison using H in the whole range on the eight split
projects. Count a project only if both letters survive across both
wordings and both write orders. With at least four such projects,
test moving near-duplicates back within the selection. Scan in order,
defer a note if its casefolded Unicode word set has Jaccard similarity
at least 0.70 to any retained note. Append deferred notes in original
order. Otherwise test candidate admission first by interleaving the
two halves, most recent half first, preserving order within each.
Use the same comparison on all projects and selectors. Never weaken a
mandatory constraint. No second choice after seeing results.

Compare prefixes of eight notes within 2,048 UTF-8 content bytes
and separately inspect coverage in the first 64 within 16,384 bytes.
Use the smaller available count within each pair. The caps cover
even eight or 64 copies of the longest note. These are offline
diagnostics. Charge the full search calls, compact structured response
bytes and elapsed stdio time needed to obtain the lists. Report initial
read and continuation costs separately from setup. Stop on snapshot,
scope, text or receipt drift, partial strict results, clipping, repeated
IDs or a chain longer than 16 pages. Do not replace failed histories.
Rerun only affected stores after fixing any measurement error.

Report paired gains and losses and all-variant coverage by project.
Reject a change for any lost complete result, new unopposed old
assignment, visibility failure, or more than two calls to obtain the
first eight notes. Any positive result would still need an independent
panel, decision safety, latency and byte qualification before adoption.
