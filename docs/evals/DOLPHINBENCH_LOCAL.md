# Local DolphinBench diagnostics

These studies measure agent behavior over a frozen raw history. They cannot
be submitted as official results. The participant neither chooses what to
remember during ingestion nor runs the pinned Azure judge. No leaderboard
claim or estimate of the full 600-task pass rate follows from these panels.

## Controls

Use the pinned Python environment, release and standard debug Memory MCP.
All private data and logs belong under the ignored target directory. Use
`D=target/dolphin-p0`, `PY=$D/venv/bin/python`,
`P=crates/eval-harness/participants/dolphinbench` and an absolute binary path.

```sh
for persona in alex morgan riley
do
  "$PY" -I -B "$P/raw_history.py" --persona "$persona" \
    --binary "$MEMORY_MCP_BINARY" --store "$D/raw-2/$persona"
done
```

Create the parent directory privately before building. Use `--verify-only`
for an existing store. Each session is a single unmodified user statement
with its narrative timestamp. Use batches of 32 via remember, regex NER and
no embeddings. Retain rejections. Compare every accepted source by ID at
the last observation time, including all continuations and whitespace, then
seal the file inventory. This uses no task labels. A fresh read-only copy
serves each task. The empty condition uses the same server and grants on
a fresh database. Each arm gets its own upstream application workspace and
the original dated user message. The agent sees no judge prompts, condition
labels, task IDs, reference answers or evaluation logs.

GPT-6 Luna runs at low effort via the installed Codex CLI. Native tool calls
come from one ephemeral app-server turn with discovered dynamic tools. The
controller executes only catalog calls. Four tools and five model responses
are the per-attempt ceilings. Parallel calls share a model response and count
separately against the tool limit. A disputed decision, transport failure
or overrun stays incomplete. Charge five responses to uncertain attempts.
An interrupted run can resume only pending cells on the original schedule.
Never replace or rerun exposed tasks.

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

The default prints the schedule without model calls. To execute a fresh
approved schedule, add `--output "$D/binding-1" --confirm-paid-codex`. For
the next scheduled panel use the new schedule as `--previous`, choose
`--contrast memory --per-persona 4`, reserve 152 responses including local
grading and choose a new output directory. Both the CLI login and a fixed
combined response limit are required. No dollar price is inferred.

## Grading boundary

The local judge uses the original explicit checks, same-call requirements,
distinct action assignment and semantic prompts. The pinned OpenAI-compatible
grader talks only to a short-lived authenticated loopback adapter. Each
distinct semantic request gets one fresh tool-free Luna conversation with
the supplied system and user messages and a matching output schema. The CLI
controls sampling. The grader's requested temperature is not guaranteed by
the CLI. Both semantic versions are supported. A failed direct comparison
can disqualify an action without a model call. Identical judge inputs reuse
the same recorded answer. A malformed or interrupted decision cannot silently
become a failed criterion. The same model in both roles creates correlated
errors and is not an independent reference judge.

Checks use the reconciled simulator log, allowing only declared optional
defaults added during application argument binding. Keep original proposed
arguments, tool responses and server logs for review. Count execution
failures separately from grading failures and unresolved attempts. Report
scheduled denominators, both pass counts and paired differences.

Run the [local grader](../../crates/eval-harness/participants/dolphinbench/study_grade.py)
in a fresh process once no cells remain pending. A run with deterministic
checks needs no paid flag. Grading a new semantic request requires a separate
explicit opt-in and shares the schedule's response allowance.

```sh
"$PY" -I -B "$P/study_grade.py" --output "$D/binding-1"
"$PY" -I -B "$P/study_grade.py" --output "$D/memory-1" --confirm-paid-codex
"$PY" -I -B "$P/study_grade.py" --output "$D/memory-1"
```

The last command verifies the grade and replays all recorded verdicts without
opening a model session. It checks the original schedules, identities,
transcripts, MCP receipts, call logs, paired catalogs and judge recordings.
Hashes detect drift against the local record. They do not authenticate the
operator. Never share the private output directory. Dollar cost remains unknown.
