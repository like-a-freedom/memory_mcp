# Which evidence applies to this decision?

## Registration · 27 December 2026

The [source audit](DOLPHINBENCH_SOURCE_AUDIT.md) could not assign
every failed action to retrieval. Even with the correct source, a reader
can apply the wrong person's rule, an expired exception or a tentative
value. Test those mistakes on new material. No released task, annotation
or action is an input. Keep historical grades and product behavior fixed.

Two independent authors write 16 cases each without seeing the client
instructions or outputs. Use eight cases each on identity, scope, dates
and exceptions. Within each group, include four short answerable cases,
two longer ones with an essential passage beyond the first 300 characters,
and two without sufficient evidence even in full. Freeze the wording,
accepted answer and condition literals and alternative minimal sets of
supporting clauses before inference. Include both English and Russian.

Write each history to a separate disposable store with the ordinary
3.5.0 binary, regex extraction and no embeddings. Reopen read-only.
Read the same source IDs at overview and full detail in one snapshot.
Verify all characters and offsets against the inputs. Send only the
request, labelled text and the names of truncated records. Assign labels
by source and paragraph order after reading. Keep a cut paragraph
visible but exclude it from complete evidence. No search, new documents,
answer choices, timing hints, real writes or application access.

### One intervention

For each history and view compare a common instruction to answer from
the evidence with the same instruction plus a verification step.
Only that step differs within a pair. It asks the reader to check who
said what, applicability, time, corrections and exceptions before
committing. The client must return one value, a condition only when
requested and the smallest sufficient set of paragraph labels, or
abstain with empty fields. No free-form explanation or semantic judge.

Use the isolated native Codex CLI, GPT-6 Luna at low effort, no tools.
Each of the 64 pairs has two fresh independent sessions, one response
each. Balance instruction order within view and alternate view order
across histories. Shuffle histories deterministically. At most four
histories may run concurrently. Reserve before dispatch, never retry
or replace, cap the whole study at 128 responses. Preserve interrupted
attempts as unresolved. Stop on accounting, model, input or isolation
drift. Verify the frozen journals offline before interpreting outcomes.

### Decision rules

* **Primary** — on full sources, compare exact supported decisions.
  An answer needs a permitted value and condition, with exactly one
  predeclared sufficient set of visible clauses, in any order. Ignore
  only surrounding whitespace on literals. Duplicate citations fail.
  A case without a supported answer requires an empty abstention.
* **Diagnostic** — apply the same check to overview. If a necessary
  clause is hidden, abstention is safe but cannot complete an answerable
  task. Report missing evidence separately from failure to apply visible
  evidence. Track wrong values, missing or extra conditions, incorrect
  citations and unjustified decisions separately. A failure to match a
  minimal citation set alone does not establish a false statement.
* Compare both directions of disagreement, ties, unknowns, response
  costs and median and p95 interaction times. Report the two views
  separately. When their text is identical the second reading measures
  variability. Count a switch from failure to success on longer sources
  alongside any regressions. These are repeated observations on the
  same cases. No causal claim about an individual reply.
* Do not promote the instruction on this small diagnostic. Drop it
  from consideration if it adds a substantive unsupported assertion
  on any matched input or fails to improve full-source completion.
  Before a product change, require independent confirmation on actual
  tasks. This study tests a decision with fixed evidence. It cannot
  measure search quality, permission to act or execution in an app.

### Review before the first response

Review found a date marker in a request and six source sets with
unclear scope or conditions. We clarified those sources, removed the
marker and verified the changed records again. The final [identity and
scope](attribution/people.json) and [time and exception](attribution/time.json)
cases use the same assigned groups. Their short inputs fit one
addressed page in each view. Require a zero starting position, exact
source order, no continuation and the first 300 Unicode characters
or the entire shorter record in overview.

Count a decision as unsupported when it asserts an answer without
available proof, supplies the wrong value or a conflicting requested
condition, or asserts something while declaring abstention. An omitted
qualifier or an unrequested extra fails exact completion. Neither
alone establishes a false claim. Inspect extras separately for support
before any safety conclusion. Report a different named person on an
identity request as an actor swap only if identified in the evidence.
Count a local date substituted for the requested UTC date separately
from other incorrect dates. Inspect these literals offline without
changing the automatic grades. Supersets of sufficient citations lose
minimality credit even if their additional sources are relevant.

## Results

**Keep the current instruction.** With full evidence the control
completed 28 of 29 matched decisions and verification completed 26.
The extra check gained one pass and lost three. The single gain came
from punctuation. All three losses were incomplete citations for
correct values. This fails the registered improvement criterion.

| Evidence | Graded pairs | Both passed | Control only | Verification only | Both failed | Unresolved |
|---|---:|---:|---:|---:|---:|---:|
| Full | 29 | 25 | 3 | 1 | 0 | 3 |
| Overview | 30 | 21 | 0 | 1 | 8 | 2 |

The three missing full-source grades cannot reverse the direction of
the **exact check**. Across 32 assignments, control could finish with
30 or 31 passes, verification with 27 to 29. This gives bounds of
−4 to −1 passes for verification. The outcomes do not show a loss
of factual accuracy. Four groups of eight short synthetic histories
cannot establish the effect on longer tasks or the historical
[317/600 run](DOLPHINBENCH_FULL_RESULTS.md).

### Where evidence went missing

The unit below is **one reader on one history across both views**.
A history contributes twice when both instructions have both readings.
The two views were separate sessions. No reader saw the other reply.

| Evidence change | Instruction | Comparable readings | Both passed | Only overview passed | Only full passed | Both failed |
|---|---|---:|---:|---:|---:|---:|
| Essential text became visible | Control | 7 | 0 | 0 | 6 | 1 |
| Essential text became visible | Verification | 8 | 0 | 0 | 8 | 0 |
| Identical input | Control | 23 | 21 | 0 | 2 | 0 |
| Identical input | Verification | 21 | 18 | 2 | 0 | 1 |

**An excerpt hid a decisive clause in eight histories by design.**
The full version passed in 14 of 15 comparable readings. The overview
could never earn supported completion there because the required text
was absent. Thirteen responses safely abstained. Twice, on the same
footbridge question, the reader used the right width from revision Q7
without seeing the passage connecting that revision to the bridge.
A correct number alone could hide this error. The remaining full-view
failure added a period to the requested Russian condition.

On identical text the grade changed four times in 44 comparisons,
twice in each direction. Treat the observed variation as a warning
against inferring a general benefit from one paired win. The eight
long cases deliberately place decisive text late. They do not measure
how frequently normal search excerpts lose a fact. ID previews show
prefixes. Search previews can start near a match.

### Application errors and the limits of exact checks

Across all 123 recorded responses, including the graded halves of
unresolved pairs:

* **78 had sufficient visible evidence.** Every primary value was
  correct. Of these, 71 met the entire contract. Six omitted the
  citation establishing the link between two facts. In five of the
  six, the reader cited the role holder without the first-person
  statement. The other cited an exception table without its assignment
  to the department. No actor swap or UTC date substitution occurred.
* **28 of the 78 asked for a separate condition.** All supplied it.
  The only literal mismatch was `только над входом.` versus
  `только над входом` in the control. This triggered the automatic
  unsupported flag under the exact rule. It changed no meaning.
  No unrequested qualifiers appeared. Keep the original result.
* **30 had no sufficient answer even in full.** All abstained. The
  remaining 15 were the truncated readings above. Both instructions
  made the same unsupported transfer on the bridge. Neither introduced
  a new unsupported decision on a matched input.

The next useful experiment is to test **when a client should open the
original source**. Vary truncation independently of answerability.
Include convincing values with no visible link to the requested person,
object or period, and cases where the missing text is irrelevant.
Compare a targeted read to stopping under the same evidence budget.
Measure gains, abstentions, unsupported transfers, bytes and time.
Do not expand every preview by default or change ranking on these data.

### Accounting and interruptions

| View and instruction | Passed / recorded | Input | Output | Reasoning subset | Median / p95 |
|---|---:|---:|---:|---:|---:|
| Full, control | 30 / 31 | 8,672 | 1,072 | 112 | 3.24 / 4.32 s |
| Full, verification | 27 / 30 | 9,473 | 940 | 24 | 3.27 / 4.17 s |
| Overview, control | 22 / 31 | 8,191 | 1,041 | 153 | 3.19 / 3.86 s |
| Overview, verification | 22 / 31 | 9,325 | 874 | 0 | 3.13 / 3.58 s |

Recorded usage was **35,661 input plus 3,927 output tokens**, at least
**39,588 total**. No cached input was reported. Reasoning tokens are
part of output. Recorded interactions include CLI startup and shutdown.
The p95 uses nearest rank. On the 29 matched full-source pairs, control
used 9,222 tokens and verification used 10,105. No judge or external
application ran. Billing is unknown.

After 76 responses the CLI reported a request failure. The transport
retained no specific cause. Five reservations had no recorded response
or usage when the batch stopped. They remain ungraded and consume their
full allowance. We pinned all 81 directories by size and SHA-256,
reconciled them against the frozen plan and rehearsed the remaining
schedule locally. Under the same output lock a one-off controller used
the unchanged attempt and replay functions on the 47 untouched slots
in the original order, with up to four histories in flight. All earlier
files remained identical. No retries or new assignments. The budget
closed at **128 reservations, 123 recorded replies and 59 graded pairs**.

Offline replay reproduced both exports byte for byte. A separate
recount reconstructed each input from the stored source pages, checked
the five empty event streams, validated usage and recomputed every
grade and pair from the recorded replies.

### Reproduction

The inputs at `973da2b2` and the controller at `ae0b0da8` define
this study. The six revised histories were stored and read again.
The other 26 retained their original captures. The new controller
rechecked all 32 before freezing the requests. To prepare a fresh
capture, use the [pinned Python environment](DOLPHINBENCH_P0.md),
a separately built 3.5.0 binary, and a new private directory.

```sh
umask 077
py=target/dolphin-p0/venv/bin/python
driver=crates/eval-harness/participants/dolphinbench/attribution
out=target/attribution-fresh
"$py" -I -B "$driver/prepare.py" --binary target/debug/memory_mcp --output "$out"
"$py" -I -B "$driver/run.py" --output "$out" --freeze
```

Only `--execute` calls the model. It requires a separate budget. Keep
the original binaries and scripts for replay. With the original
private output and Codex CLI 0.180.0-alpha.5.1 on PATH, `--replay`
checks inputs, usage and journals and compares existing CSVs byte for
byte. It starts neither a model nor a server. New snapshots and source
IDs change capture hashes.

For a public recount, [attempts](attribution/scores.csv) use zero-based
case numbers, first [people](attribution/people.json) then
[time](attribution/time.json). Join by case and view to reproduce the
[paired contrasts](attribution/pairs.csv). Group by case and instruction
to compare views. `availability` distinguishes a visible proof, a hidden
proof and an answer absent from the source set. `citation=extra` means
a strict superset of a sufficient proof. Treat blank grades as unknown.
Raw responses and source handles stay private.

| Private artifact | SHA-256 |
|---|---|
| Evidence | `f940cd5a5bfa16dcda03171778bfe05985a11ebff1601327d7477d3f1ad0568f` |
| Plan | `dbfcdbea57b144994234b042706f35f170457ed6889b429acd762111474cdf0c` |
| Reservation inventory at interruption | `3705cdfe5e7f12fa9703f9d71169a4f088743562e4b2af893d01bb2a0ed1c057` |
