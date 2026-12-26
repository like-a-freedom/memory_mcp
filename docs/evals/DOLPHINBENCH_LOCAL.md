# Local DolphinBench diagnostics

Use this protocol to measure task completion over a frozen raw history.
The [full protocol](DOLPHINBENCH_FULL.md) uses GPT-6 Luna as actor
and GPT-6.1 Terra as the sole semantic judge.
The [four closed comparisons](README.md#confirmed-task-completions)
used GPT-6 Luna for the actor and a separate local judge through Codex CLI.
Azure is unnecessary for these runs. Only [15 of the 600 tasks](DOLPHINBENCH_PILOT.md#frozen-history-agent-diagnostic)
can be scored by direct checks alone.

The agent did not choose what to save during ingestion. The local judge
differs from the upstream judge. Keep the results out of official submissions
and [offline imports](DOLPHINBENCH_IMPORT.md). Historical commands below
record the original budgets. Any further paid run requires its own limit.

## Controls

Follow the [pinned setup](DOLPHINBENCH_P0.md) for the upstream checkout,
Python environment and default debug Memory MCP build. Keep all private
inputs and recordings under an ignored directory. In a fresh checkout:

```sh
umask 077
D="$PWD/target/dolphin-p0"
PY="$D/venv/bin/python"
P="$PWD/crates/eval-harness/participants/dolphinbench"
export MEMORY_MCP_BINARY="$PWD/target/debug/memory_mcp"
mkdir "$D/raw-2"
for persona in alex morgan riley
do
  "$PY" -I -B "$P/raw_history.py" --persona "$persona" \
    --binary "$MEMORY_MCP_BINARY" --store "$D/raw-2/$persona"
done
```

Use `--verify-only` for an existing store. Each session is a single unmodified user statement
with its narrative timestamp. Use batches of 32 via remember, regex NER and
no embeddings. Retain rejections. Compare every accepted source by ID at
the last observation time, including all continuations and whitespace, then
seal the file inventory. This uses no task labels. A fresh read-only copy
serves each task. The empty condition uses the same server and grants on
a fresh database. Each arm gets its own upstream application workspace and
the original dated user message. The agent sees no judge prompts, condition
labels, task IDs, reference answers or evaluation logs.

Before a new comparison, [verify the simulator and client](DOLPHINBENCH_MEASUREMENT_AUDIT.md#reproduce-the-checks).
Use the same participant revision in both arms. As of 27 December the
participant checks the advertised `recall` schema before dispatch. Invalid
proposals consume a call and leave a client refusal in the journal. The
participant never repairs the arguments or retries on the actor's behalf.
The December 25 run sent those proposals to the server.

## Native Codex execution

GPT-6 Luna executes tasks. GPT-6.1 Terra alone judges semantic checks in
new full, history-versus-empty (`memory`) and two-server (`server`) studies.
The `binding` control uses only deterministic checks. Earlier paired
trials used Luna for both roles and remain available for offline replay. Each
role runs at low reasoning effort through Codex CLI. Use a CLI
on PATH that acknowledges [isolated dynamic tools](https://github.com/openai/codex/blob/main/codex-rs/app-server/README.md).
The studies below tested 0.179.0-alpha.3 from the published OpenAI package in
a private directory. Version 0.177.4 ignored the option and exposed built-ins
to a synthetic local model endpoint despite disabled feature flags. A CLI
may handle a call internally, generating another usage event without a
corresponding application receipt. Such a boundary invalidates the attempt.
The exact contents of unreported calls in earlier runs are unknown.

On Apple Silicon the following private installation reproduces the tested
CLI without changing a global installation. Run it in the shell that will
launch the study. The digest covers this exact platform package.

```sh
CLI_HOME="$(mktemp -d "$D/cli.XXXXXXXX")"
(
  set -eu
  cd "$CLI_HOME"
  archive="$(npm pack --silent --ignore-scripts @openai/codex@0.179.0-alpha.3-darwin-arm64)"
  printf '%s  %s\n' 61b65451b50fa090c27e844dd7090379177383f7660929ebd139de15161e29be "$archive" | shasum -a 256 -c -
  tar -xzf "$archive" package/vendor/aarch64-apple-darwin/bin/codex
  printf '%s  %s\n' c8eba1e4adf1d85cbce1284669bc4b21f06391d6a0ae9d041c6e3d8c0391d310 package/vendor/aarch64-apple-darwin/bin/codex | shasum -a 256 -c -
) && export PATH="$CLI_HOME/package/vendor/aarch64-apple-darwin/bin:$PATH"
```

Check the server before dispatching a task. Each new thread must confirm
`isolatedDynamicTools`, read-only permissions, the requested model and effort.
The agent gets only the discovered catalog. The judge gets no tools. The
thread has no environment selection, project instructions, prior sessions
or delegation. Each user request is one app-server turn with a separate
usage event per model response. Only verified catalog calls count as actions.

The default five-response limit allows four tool calls. For native memory
studies `--turn-limit N` permits N responses and N−1 tool calls. Parallel
calls share a response and consume separate action slots. The controller
records the limit privately and checks the upstream settings schema before
inference. Reserve the entire limit for uncertain attempts. Resume only
pending cells on an unchanged schedule with `--resume`. To stop a panel
permanently use `study_grade.py --output DIR --close-partial`. This releases
only an untouched suffix and leaves it explicitly unstarted. Never replace
or retry an attempt. Label any new study of previously exposed tasks as
exploratory.

## Paired calibration without model calls

Use the frozen stores and executable from the same configuration. This
preview selects 40 tasks per history from the release hash order. All
600 tasks have been exposed. Do not pass prior exclusions for this
calibration. The command creates no run and authorizes no spending.

```sh
CSV=docs/evals/dolphinbench-calibration-2026-12-27.csv
"$PY" -I -B "$P/calibration.py" | cmp - "$CSV"
"$PY" -I -B "$P/study.py" --contrast memory --per-persona 40 \
  --stores "$D/stores" --binary "$MEMORY_MCP_BINARY" \
  --calibration "$CSV" --turn-limit 8 --max-responses 2400
```

Check `model` and `judge` in the preview. The 1,920 responses cover
the worst case for 240 actor attempts only. The [27 December registration](dolphinbench-calibration-2026-12-27.json)
binds the [assignment](dolphinbench-calibration-2026-12-27.csv), 3.4.0
binary, three freeze receipts and a single combined ceiling of 2,400.
This leaves at least 480 slots for Terra after actor reservations.
The ceiling applies to this study once. Another run needs separate approval.
Both arms share the same dated prompt, low reasoning effort and judge.
Use a fresh schedule for each new comparison. The grader rejects paid
grading of historical Luna pairs and refuses a change of judge.

## Full release with one history per task

`--contrast full` schedules every released task once. It rejects exclusions,
sampling and a second binary. Tasks alternate across histories in the
release-keyed order below. Use the same CLI on PATH for both roles. The
[full study](DOLPHINBENCH_FULL.md) uses the following dry run.

```sh
"$PY" -I -B "$P/study.py" --contrast full --stores "$D/raw-2" \
  --binary "$MEMORY_MCP_BINARY" --turn-limit 8 --max-responses 7200 \
  --output "$D/full"
```

The dry run verifies the release, histories and budget. It prints the
schedule without creating a run. Paid execution requires an authorized
budget and `--confirm-paid-codex`. Close every actor attempt before
[grading](#grading-boundary). Both roles spend the same response budget.

The 25 December run started before the judge changed. Its immutable
schedule still names Luna. The first grade bound Terra with
`--judge-model gpt-6.1-terra`. That exception applies only to full
schedules before binding. New full schedules already specify Terra.
The run is closed. Replay the recorded decisions offline and keep the
results local.

```sh
"$PY" -I -B "$P/study_grade.py" --output "$D/full"
"$PY" -I -B "$P/study_report.py" --output "$D/full" --stores "$D/raw-2" \
  > "$(mktemp "$D/full-evidence.XXXXXXXX")"
```

## Selection registered on 2026-12-15

Exclude the cumulative nine tasks in the previous protocol schedule, the
worked Morgan 001 example and task 002 for each persona used in rehearsal.
Sort by SHA-256 of the colon-delimited release commit, persona and zero-padded
three-digit task number. Later studies exclude all earlier schedules,
including pending and failed attempts. Prior retrieval development used
these histories, so the panels are development evidence.

1. Compare the existing JSON decision protocol with native calls on all
   remaining fully deterministic tasks. Alternate which arm goes first.
   Use the same binary and frozen history, no injected per-step counter
   and no LLM judge. The envelopes and tool instructions necessarily differ.
   Measure valid completions and all-check passes over scheduled attempts.
2. Compare history and empty memory using the same native participant.
   The participant uses the supplied date as its reference, consults records
   for missing personal context and decides whether to act. Never inject
   tool arguments or modify the request. Select the first four remaining
   tasks per persona by the same hash, without examining rubrics. Alternate
   condition order within each persona. Plan further disjoint panels only
   within the remaining response allowance.

```sh
"$PY" -I -B "$P/study.py" --previous "$D/protocol-1/schedule.json" \
  --exclude morgan-001 --exclude morgan-002 --exclude alex-002 --exclude riley-002 \
  --contrast binding --stores "$D/raw-2" --binary "$MEMORY_MCP_BINARY" \
  --max-responses 60
```

The binding run above is a historical protocol control. The original CLI
did not confirm isolation. For a new native study, choose a fresh directory
and replace the previous schedule path with the latest applicable one. Omit
`--previous` for a new independent collection with no prior exposure.

```sh
"$PY" -I -B "$P/study.py" --previous "$D/memory-2/schedule.json" \
  --contrast memory --per-persona 5 --turn-limit 8 \
  --stores "$D/raw-2" --binary "$MEMORY_MCP_BINARY" \
  --max-responses 280 --output "$D/memory-3"
```

This command previews the selection without inference. Only after approving
model usage, append `--confirm-paid-codex`. The worst-case agent reservation
is 30 × 8 responses, leaving at least 40 for judging. The combined cap applies
to a single schedule. Track a shared allowance across schedules separately.
Use the same binary and participant files until all attempts have settled.
Keep a private copy of the exact server executable for later query replay.

The CLI prints counts to standard error at startup, on resume and after each
saved attempt. Attempted includes incomplete cells. Executed means an actor
trace is available for verification. The numerator for responses includes
full reservations on interrupted cells. The denominator is the combined
schedule cap. Pending work still needs a reservation. During grading a
second counter shows eligible traces, remaining traces, ungraded cells and
distinct judge requests, including replays. Only the closed report gives
verified outcomes and the combined response count.

### Extension rule (2026-12-15)

After the 15 pairs in `memory-3`, use the revised recall guidance and error
messages from `bbcb3314` for `memory-4`. Take the next four tasks per persona,
with an eight-response limit and 210 combined responses available. If at least
60 remain after reconciling all attempts and judge requests, take exactly one
more new task per persona (`memory-5`) on the same build and settings. This
reserves 48 for the agent and at least 12 for judging. Use the preceding
schedule as the exclusion list each time. Stop there regardless of outcomes.
Show the two server builds separately. The tasks differ between builds, so
their pass rates cannot identify an effect of the guidance change.

### Comparing two server builds

Use `--contrast server` to change only the server and its published recall
interface. Both arms use the same dated participant on copies of the same
history. Keep the two binaries outside the build tree used by Cargo, and
provide different executables. The selection preview below uses the
[registered comparison](DOLPHINBENCH_SERVER_COMPARISON.md) settings.
For a new study, use the most recent cumulative schedule and a fresh output
directory. A preview makes no model request.

```sh
"$PY" -I -B "$P/study.py" --previous "$D/memory-5/schedule.json" \
  --contrast server --per-persona 3 --turn-limit 8 --max-responses 180 \
  --baseline-binary "$D/args-bin" --binary "$D/evaluated-bin" \
  --stores "$D/raw-2" --output "$D/versions-1"
```

The first invocation with `--confirm-paid-codex` freezes both binary hashes
and each agent-visible recall definition. The grader checks those definitions
and requires identical application tools and tool order within a pair.
Keep the participant files unchanged throughout execution and grading.
Use the grading commands below with the new output directory. To compare
the same searches after closing the run, use `study_report.py` with
`--replay-binary` set to the executable that produced the openings and
`--candidate-binary` set to the build under test. Replay columns apply
only to the arm matching the original executable.

Keep the two first-page measures separate. `facts_first_page` uses only
IDs in `items`. `facts_first_page_with_previews` also accepts IDs in
`other_matches`. The `candidate_` columns use the same definitions. Both
deduplicate facts across openings. A listed ID need not contain the full
source text or establish the answer.

During this offline replay only, a typed `rate_limited` error with
`retryable: true` triggers another read with the same arguments. Each
arm can wait up to 61 seconds per task, shared across openings, expansions
and cursors. The report counts refusals in `original_throttles` and
`candidate_throttles`, separately from successful pages. Another error,
a clock change or a refusal after the final wait stops replay. Failed
agent calls stay failed. No agent or judge call is retried.

## Grading boundary

The local judge uses the original explicit checks, same-call requirements,
distinct action assignment and semantic prompts. The pinned OpenAI-compatible
grader talks only to a short-lived authenticated loopback adapter. Each
distinct semantic request gets one fresh tool-free judge conversation with
the supplied system and user messages and a matching output schema. The CLI
controls sampling. The grader's requested temperature is not guaranteed by
the CLI. Both semantic versions are supported. A failed direct comparison
can disqualify an action without a model call. Identical judge inputs reuse
the same recorded answer. A malformed or interrupted decision cannot silently
become a failed criterion. A different judge model can still share biases
with the agent. Neither model supplies an independent human reference.

Checks use the reconciled simulator log, allowing only declared optional
defaults added during application argument binding. Keep original proposed
arguments, tool responses and server logs for review. Count execution
failures separately from grading failures and unresolved attempts. Report
scheduled denominators, both pass counts and paired differences.

Run the [local grader](../../crates/eval-harness/participants/dolphinbench/study_grade.py)
in a fresh process once no cells remain pending. A run with deterministic
checks needs no paid flag. Grading a new semantic request requires a separate
explicit opt-in and shares the schedule's response allowance. Set
`RUN` to a new, authorized Terra study. For existing grades use only
the second command.

```sh
"$PY" -I -B "$P/study_grade.py" --output "$RUN" --confirm-paid-codex
"$PY" -I -B "$P/study_grade.py" --output "$RUN"
```

The last command verifies the grade and replays all recorded verdicts without
opening a model session. It checks the original schedules, identities,
transcripts, MCP receipts, call logs, paired catalogs and judge recordings.
Hashes detect drift against the local record. They do not authenticate the
operator. Never share the private output directory. Dollar cost remains unknown.

The judge uses the agent's CLI by default. To use a separate isolation-capable
CLI for a new Terra study, supply `--judge-cli /absolute/path/to/codex`
at first grading. The CLI digest, version, code and schedule are pinned
before a paid decision. An interrupted or invalid decision blocks a verdict.
Use separate processes for agent execution and grading.

## Verification and visibility

The live CLI wire test uses an empty login and a private loopback endpoint
that refuses inference after recording the synthetic request. It checks for
extra tools, duplicate prompts and an unexpected environment. Run it before
changing CLI versions.

```sh
DOLPHINBENCH_TEST_CODEX="$(command -v codex)" PYTHONPATH="$P:$D/upstream" \
  "$PY" -B -m unittest test_native_live
```

Only the original private run directories support the following replay.
Write the report to a fresh file.

```sh
"$PY" -I -B "$P/study_report.py" --output "$D/memory-3" \
  --stores "$D/raw-2" > "$(mktemp "$D/memory-3-evidence.XXXXXXXX")"
```

The report only accepts an already graded panel. It rechecks the receipts,
judge replay and frozen source map. Only then does it join returned IDs to
the annotated source sessions. For each required fact it counts whether
any listed source appeared and whether the union of verbatim fragments
covered a listed source in full. Overlaps count once, gaps stay visible.
A source hit does not establish that the agent used the fact. Other records
can carry the same information. These diagnostics never affect a grade,
a query, a prompt or an action. Counts of application calls include reads.
Blank scores denote ungraded attempts.

Count one successful search per opening with `query`, `hints` or both.
`hint_queries` includes the subset with mandatory terms reported in
`constrained_hint_queries`. Digits in either field count once per search.
`facts_with_source` and `facts_with_full_source` concern primary items.
`facts_with_previews` also accepts a verbatim `other_matches` excerpt at
its own offset. Those extra excerpts never fill gaps in a full read.
`prior_*` counts results received before the first request for a checked
action. A parallel read in the same model response is too late. Leave
these columns blank when there was no such request.

`empty_first_query` and `facts_first_query` describe the first successful
search opening. They stay blank without one. The second counts facts
with a listed source among its primary items. `limited_queries` and
`partial_only_queries` count openings carrying the corresponding
`selection_limit` and `partial_matches_only` signals. A single opening
can have both. `failed_snapshot_clocks` counts refusals where the caller
sent a snapshot and at least one explicit time cutoff together.

Some required facts refer to the same message. `listed_sources` and
`stored_listed_sources` count distinct annotated messages within a task.
`facts_with_stored_source` counts facts linked to at least one accepted
message. `shared_source` means a message occurs on every fact's list.
It says nothing about whether that message alone answers the request.
`listed_sources_seen` counts distinct listed messages returned in primary
items. `listed_sources_with_previews` also includes leads in previews.
`listed_sources_full` requires complete, gap-free primary text.

Use the same report command with `--by-read` for one row per actual
`recall` in graded tasks. Join on `persona,task,arm`. Tasks without
a read have no row. `order` is the one-based tool reply position among
all tools. `when` is `before`, `not_before` (including parallel calls)
or `no_action`. Attempted selectors and detail use fixed labels.
`window_requested` records a date range in the arguments. `filtered`
records a range actually applied on this page, including a cursor page.
`ambiguous_axis` means the server declined a range without an explicit
axis. Older reports used `filtered` for the request alone. Refusals
have blank result counters. `source_bytes` sums UTF-8 bytes of primary
source fragments. `linked_facts` counts facts with a listed primary
source on this page. `new_facts` credits the first such page in reply order.
Do not infer which parallel call the agent relied on. `more` records a
cursor offer. The command excludes offline replay probes and omits text,
source IDs, opaque handles and error messages.

Use `--by-check` instead for one row per required check on completed
traces. `check` and `action` are one-based in rubric order, with
actions numbered on first appearance. Global checks have no action.
`tool_available` records whether the verified catalog offered the
required action tool (1 or 0, blank for global checks). A missing
tool leaves the original `no_call` outcome and grade intact. An
offered tool can still lack the necessary state or permissions.
`assigned` records the released grader's final decision. `evaluated`
and `positive` count candidate decisions before matching distinct calls.
`matched` is one if any such decision passed. A blank means there was
no field decision. Use `stage` to distinguish `no_call`, `blocked_direct`,
`field_absent`, `direct`, `semantic` and `global`. The report omits
payloads, expected values and judge instructions. Neither detail view
allows search replay or new inference.

Separate the following units when diagnosing failures.

* **Actions.** A passing action requires one distinct call that satisfies
  every check. A missing call, incompatible direct fields, a failed
  semantic requirement and competition for a single valid call have
  separate counts. Global checks sit outside these groups.
* **Fields.** A field hit means at least one candidate passed that check.
  Hits can belong to different calls. `unmatched_paths` lists direct
  fields that failed on every available call. Missing calls count
  separately. A semantic check can lack a call, be blocked by a direct
  mismatch on every call or lack a value on all eligible calls.
* **Judging.** `semantic_reached` counts required checks that reached
  a judge at least once. `semantic_votes` and `semantic_yes` count
  individual candidate decisions, including reuse. `judge_inputs` counts
  requests before deduplication. A request can cover several fields.
  Only distinct recorded inputs spend responses.

### Replay search on recorded queries

Set `ORIGINAL` to the executable saved before the study and `CANDIDATE`
to the server under evaluation. Both must be trusted local binaries.

```sh
"$PY" -I -B "$P/study_report.py" --output "$D/memory-3" \
  --stores "$D/raw-2" --replay-binary "$ORIGINAL" \
  --candidate-binary "$CANDIDATE" > "$D/memory-3-audit.csv"
```

The optional replay requires the original binary's SHA-256 from the schedule.
It reopens each successful query on the frozen store at its recorded
`valid_at` and `known_at`. The two canonical timestamps must match down to
the last digit. Each server issues its own snapshot. A continuation or
refinement must keep that snapshot and the applied axis and bounds.
Only the separate partition diagnostic requests different date ranges.
An original first page must reproduce its items, supplementary previews,
limitations, window, cursor presence and all other visible fields. Only
opaque handle values may change. Follow that server's
own continuations and try `include_partial` after a nonempty strict result
when applicable. Reject a changed strict prefix. A cursor or ID read never
starts another query. Preserve both fields of a combined search, including
in dated partitions. A search with `hints` has no strict expansion or
first-word probe. Replay coverage by page counts primary items only.
Omit `--candidate-binary` for this analysis alone.

Add `--replay-before-action` to either replay to restrict it to searches
whose results arrived before the first request for a checked action.
The `replay_scope` of these rows is `before_action`. A checked action
with no earlier searches has zero replayed queries. A task without that
action keeps its grade and has blank replay fields. Original trace
counters still cover the whole task. Compare with `prior_queries`.

On both servers, check the text of every primary item and supplementary
preview at its Unicode scalar offset in the mapped session. This includes
pages reached only in replay. A missing source, wrong offset, empty
fragment or unavailable item in a search stops the report. An unavailable
position on a recorded ID read supplies no evidence. Matching an excerpt
shows that the source was visible. The excerpt can still omit the fact.

By default the candidate receives the same query and cutoffs for the first
page only. Replayed rows carry `original_sha256` and, when comparing builds,
`candidate_sha256`. The report checks both executables before and after the
reads and stops before writing the CSV if either digest changes.
Compare `changed_queries` (ordered primary IDs) with `changed_first_pages`
(all visible first-page fields). With `--candidate-stages`,
`changed_selections` compares ordered distinct primary IDs across
each server's own continuations. `changed_page_chains` counts searches
with any difference across the opening and subsequent pages, including
excerpt, warning, preview or page boundary changes. It compares an
ordered sequence of per-page digests in memory. Private handle values
are ignored and continuation availability is preserved. Compare
`original_pages` with `candidate_pages` for the two traversal totals.
These comparisons exclude the subsequent diagnostic probes.

Stage probes use recorded query terms and timestamps. Keep an ambiguous
range unapplied. Stop on any loss of an explicit axis, change of applied
window or inconsistent ambiguity.

With `--candidate-stages`, `--window-page-budget` limits offline reads
for one search across all its observation partitions and their cursors.
The default is 256. Exhaustion stops the report. Record any higher limit
for the entire run, for example `--window-page-budget 1024`.
`candidate_window_page_budget` records that per-search limit and
`candidate_window_pages` sums actual reads across the task. This replay
uses no model calls. It cannot change a grade or supply annotations to
the server.

### Compare one alternative opening

For a closed study, pass a trusted local server to the following command.

```sh
"$PY" -I -B "$P/study_report.py" --output "$D/full" \
  --stores "$D/raw-2" --probe-openings "$CANDIDATE" > "$D/openings.csv"
```

This mode uses one binary. It emits rows only when the first successful
search before a checked request used `query` without `hints`. A later
query cannot replace an ineligible first opening. The command checks
the recorded first page at both original clocks. It stops on drift,
ignoring only opaque handle values. Each alternative independently uses
the fresh snapshot, or its cursor alone for the first continuation.

* `original` is the recorded page. `overview` changes the detail only.
  `hints` uses the exact same text as optional clues, dropping
  `include_partial`. `hints_overview` combines these two changes.
  A `cursor` row appears only for an offered continuation.
* `linked_facts` and `full` count facts with any primary fragment and
  complete primary text on that page. `unlisted_items` counts primary
  items outside the annotated source list. `source_bytes` covers the
  UTF-8 text in primary items only. An unlisted source can still help.
* `gained` and `lost` compare fact sets against the original page.
  For a cursor only additions are useful. `combined_full` counts facts
  with a complete listed text across both pages, including contiguous
  fragments. `new_to_prior` counts additions still missing after all
  of the agent's actual earlier reads. Never add counts across probes.

No alternative supplies context to the actor. Optional clues can drop
a necessary condition. Inspect wrong matches as well as added sources
before considering a change in behavior.

### Follow one unused continuation

Use the original executable for an analysis of what was available in
the recorded run. A different trusted build must reproduce each page
leading to the unused cursor.

```sh
"$PY" -I -B "$P/study_report.py" --output "$D/full" \
  --stores "$D/raw-2" --probe-continuations "$MEMORY_MCP_BINARY" > "$D/next.csv"
```

For each unfinished search before the first checked request, reopen
the original search at both clocks and follow its recorded path using
fresh handles. Stop on a changed page, clock, window or repeated cursor.
Take just one additional page. Exclude direct ID reads. A later call
can have found the same source independently.

Join the offering page to `--by-read` by persona, task, arm and `order`.
`selector` describes that page. `new_to_prior` counts added links beyond
all actual pre-action primary items. `closes_gap` requires at least one
addition and coverage of every required fact. `continued` means yet
another page is available. These probes are independent. To simulate a
single extra call, choose by an observable rule such as latest offer.
Choosing by the largest gain uses the answer key.

### Check direct source access

After closing the grades, check whether listed evidence could be read by
ID without using any search terms. The probe opens the frozen history
read-only. The actor never receives the annotated IDs or probe replies.

```sh
"$PY" -I -B "$P/study_report.py" --output "$D/full" \
  --stores "$D/raw-2" --probe-visibility "$MEMORY_MCP_BINARY" > "$D/visibility.csv"
```

Each history arm gets an anchor row (`order=0`) per task, including
ungraded attempts. It uses midnight UTC on the task date, with knowledge
as of the frozen store. Each successful search in a graded trace also
gets a row at its two returned clocks and applied window. Join to
`--by-read` by persona, task, arm and `order`. Declined filters remain
unapplied. The probe uses fresh handles, validates the requested scope
and follows continuations until each readable text matches its frozen
session in full. An unavailable placeholder must omit the source ID
and content.

Compare `listed_sources`, `stored_sources` and `readable_sources`.
`readable_facts` counts requirements with at least one directly readable
source. This separates missing data and visibility issues from search
misses. Readability alone says nothing about ranking or how much the
agent actually read. Keep these probes outside the score and tool budget.

### Closed 30-pair server comparison

The [30-pair trial](DOLPHINBENCH_RECALL_TRIAL.md) used the following
offline assignment preview after the nine-pair study. The example uses
the original artifact names. The completed directory is sealed.

```sh
"$PY" -I -B "$P/study.py" --contrast server --per-persona 10 \
  --previous "$D/versions-1/schedule.json" --stores "$D/raw-2" \
  --baseline-binary "$D/evaluated-bin" --binary "$D/followup/final-bin" \
  --turn-limit 8 --max-responses 600 --output "$D/versions-2"
```

For offline verification of the closed run, use the matching CLI and
participant revision with the original history inventory and receipts.

```sh
"$PY" -I -B "$P/study_grade.py" --output "$D/versions-2"
"$PY" -I -B "$P/study_report.py" --output "$D/versions-2" --stores "$D/raw-2"
```

### Discovery comparison

The [discovery study](DOLPHINBENCH_DISCOVERY.md) used the first 10
available tasks per history for the agent trial and the last 20 for an
independent retrieval comparison. Preview the original agent assignments
without model calls using the archived executable paths.

```sh
"$PY" -I -B "$P/study.py" --contrast server --per-persona 10 \
  --previous "$D/versions-2/schedule.json" --stores "$D/raw-2" \
  --baseline-binary "$D/followup/cases075-bin" \
  --binary "$D/retrieval-next/trial-bin" \
  --turn-limit 8 --max-responses 600 --output "$D/versions-3"
```

Verify the completed [paired comparison](DOLPHINBENCH_DISCOVERY.md#agent-results)
offline using the saved receipts. Omit all paid switches. Use the reporting
code that counts both search fields. Set `ORIGINAL` to either scheduled
executable to replay just that arm.

```sh
"$PY" -I -B "$P/study_grade.py" --output "$D/versions-3"
"$PY" -I -B "$P/study_report.py" --output "$D/versions-3" --stores "$D/raw-2"
"$PY" -I -B "$P/study_report.py" --output "$D/versions-3" \
  --stores "$D/raw-2" --replay-binary "$ORIGINAL"
```

For a future comparison pass **both** of these exclusions. Together
they cover 205 distinct tasks, including 60 retrieval-only assignments.
Use a new private output directory and a separate authorized budget.

```sh
--previous "$D/versions-3/schedule.json" \
--previous docs/evals/dolphinbench-discovery-exclusions-2026-12-15.json
```
