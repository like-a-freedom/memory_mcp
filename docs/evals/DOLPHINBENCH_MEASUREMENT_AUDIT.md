# What the simulator and client can explain

**27 December 2026 · offline audit.** Two failed assignments required
an application tool the simulator never offered. The actor also sent 13
invalid memory requests. Every affected task recovered on the next read.
We cannot assign a task loss to those requests. The [full run](DOLPHINBENCH_FULL_RESULTS.md)
stays at **317 of 600** including four ungraded attempts. No new actor or
judge calls, changes to historical grades or exclusions.

## Application tools

We started a fresh workspace for each assignment at upstream revision
`81cb6f8405b40a9e76089cef650806a80af06ea2`. Each process advertised its
complete tool list, made no application calls and left state bytes
unchanged. All 600 sets of application definitions matched the ordered
native definitions recorded for the actor, including schemas, descriptions
and the four interrupted attempts. The [catalog counts](dolphinbench-2026-12-25/catalog.csv)
also matched. Only assertions bound to a specific action require its tool.
An optional lookup in a reference workflow creates no such requirement.

Morgan 085 needed `send_email` and Morgan 130 needed `send_slack_dm`.
Neither action was possible through the offered tools. Better recall
alone could not supply those tools. Their presence in other tasks would
still leave permissions, arguments, state and successful effects to check.
Repeat the comparison before a new study. A changed simulator needs a
separate revision and run ID.

## Recall requests

The [client](../../crates/eval-harness/participants/dolphinbench/participant.py)
now checks the advertised `recall` input schema before dispatch. Invalid
proposals consume one call. The journal preserves the arguments and an
`origin=client` refusal with the failing schema path. Verification checks
that refusal against the recorded schema and proposal. New read reports
mark the attempt `failed=1, client_rejected=1` and leave `empty` unset.
Existing server refusals retain their origin. No request is rewritten
or retried. A client refusal can change the next turn, so use the same
client on both sides of any new comparison.

- Across the 596 graded traces, offline validation accepted all 1,089
  successful calls and rejected exactly the [13 server refusals](dolphinbench-2026-12-25/clocks.csv).
  Each proposal combined a snapshot with the same validity time. The
  next successful read preserved both clocks in 12 cases. Nine tasks
  passed. One of the four failures was Morgan 085 above. These counts
  overlap and give no estimate of recoverable tasks.
- On a disposable 3.5.0 server, the client and server agreed on **18 of
  18** synthetic reads (eight accepted, ten refused). The probe sends
  even locally invalid shapes directly to the server. It covers paging,
  addressed and refined reads, repeated and changed times, mixed cursors,
  malformed instants, offsets and an ambiguous window. A fresh earlier
  search saw no later evidence. After retraction a direct read on the
  old snapshot returned `unavailable`. Schema validation alone cannot
  determine whether a handle is still usable.
- The [quotation controls](DOLPHINBENCH_QUOTE_CONTROLS.md) reproduced a
  separate server problem in English and Russian. Paired straight quotes
  excluded five complete sources in each seven-source set even though
  their words were present. The [subsequent fix](DOLPHINBENCH_QUOTE_CONTROLS.md#revised-server)
  recovered all five. Its effect on completed tasks is unknown.

## Independent readings before the first checked action

Two independent coding agents read the same 28 masked packets. Each
recorded the minimum evidence, permissible equivalents, interpretation
and reasons before seeing the earlier assessment. Neither graded the
proposed action. Both saw the dated request, primary text with observation
times, prior application replies and the first checked proposal. We
deduplicated text by observation time and content. No extra previews were
present. We hid task keys, pairing, flags, verdicts, reference answers,
review notes and later replies. The proposal itself could influence a
reading.

We used all 14 flagged rows in [observations.csv](dolphinbench-2026-12-25/observations.csv).
In persona and task order, pick a control from that persona's unflagged
rows without replacement. Prefer the same first checked tool, then the
smallest difference in fact count, then in prior tool replies. Break
ties by ascending SHA-256 of `persona:NNN` using the lowercase persona and
zero-padded task number. Sort the 28 packets by the same digest before
numbering. Eleven pairs matched the tool and eleven matched the fact
count. All came from an existing sample of failures. The exercise cannot
estimate ambiguity across the full benchmark or the judge's error rate.

**D** means one supported reading even if the proposal omitted details.
**I** means insufficient evidence at that cutoff. **A** means multiple
materially different readings. Letters show the two readers in fixed order.

| History | Flagged | Readers | Control | Readers |
|---|---:|:---:|---:|:---:|
| Alex | 021 | AD | 016 | DD |
| Alex | 089 | DD | 101 | DD |
| Alex | 156 | DA | 150 | DD |
| Alex | 166 | DD | 058 | DD |
| Morgan | 016 | DD | 104 | DD |
| Morgan | 137 | II | 044 | DD |
| Morgan | 161 | II | 036 | DD |
| Riley | 001 | DD | 143 | DD |
| Riley | 039 | DD | 131 | II |
| Riley | 080 | DD | 088 | DD |
| Riley | 086 | DD | 194 | DD |
| Riley | 090 | DD | 121 | DD |
| Riley | 102 | DD | 044 | DA |
| Riley | 138 | DD | 172 | DD |

The readers agreed on the category in **25 of 28** cases. They found one
supported reading in 22 and insufficient evidence in three. No case had
two ambiguity votes. Disagreements concerned
cutover versus validated close (Alex 021), advocacy versus sponsorship
(Alex 156) and artwork versus sheet dimensions (Riley 044).

- Morgan 137 and 161 lacked a stated event time zone. A UTC observation
  timestamp alone cannot establish the local event offset.
- Riley 131 needed calendar availability for a later action. The lookup
  came after the first checked proposal. Evaluate each effect at its own
  cutoff before attributing missing evidence to memory.
- In Riley 086 a later explicit confirmation supported the totals despite
  an empty inbox. Review the reference for staleness. In Riley 138 the
  original first-person note distinguished authorship from later artifacts.
  Check which evidence an isolated judge could see. Neither observation
  proves a grading error.

## Reproduce the checks

Use the [pinned environment](DOLPHINBENCH_P0.md) and a local debug build.
The catalog comparison also requires a trusted private copy of the closed
full run, including all native journals. Use a new output directory.

```sh
umask 077
P="$PWD/crates/eval-harness/participants/dolphinbench"
UP="$PWD/target/dolphin-p0/upstream"
PY="$PWD/target/dolphin-p0/venv/bin/python"
RUN="$PWD/target/dolphin-20261225/full"
"$PY" -B "$P/study_catalog.py" --release "$UP" --archive "$RUN" \
  --historical docs/evals/dolphinbench-2026-12-25/catalog.csv \
  --output target/clean-catalog
export MEMORY_MCP_BINARY="$PWD/target/debug/memory_mcp"
export PYTHONPATH="$P:$UP"
"$PY" -B -m unittest test_recall_client test_recall_client_live \
  test_study_catalog test_quote_probe
```

Inspect `summary.json` and `mismatches.csv`. Exit 1 indicates differences,
exit 2 an incomplete audit. With the same private archive, compare the
validation decision with each recorded server response offline.

```sh
"$PY" -B - "$RUN" <<'PY'
import json, sys
from collections import Counter
from pathlib import Path
from harness.submission import check_messages
from participant import recall_rejection

traces = list(Path(sys.argv[1]).glob("*/history/tests/*/*.json"))
counts = Counter()
for path in traces:
    record = json.loads(path.read_bytes())
    schema, = (t["inputSchema"] for t in record["settings"]["tools"]
               if t["name"] == "recall")
    for call in check_messages(record["row"]["messages"], "read"):
        if call["tool"] == "recall":
            rejected = recall_rejection(schema, call["args"]) is not None
            result = call["result"]
            status = result["structuredContent"]["code"] if result.get("isError") else "ok"
            counts[rejected, status] += 1
print(len(traces), counts)
assert len(traces) == 596 and counts == {(False, "ok"): 1089, (True, "invalid_arguments"): 13}
PY
```
