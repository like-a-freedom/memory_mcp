# Intent-first source reader — failed development pilot

One registered offline native Apple Silicon capture, acceptance SHA256
`a5bd02269c0aedae3e5b9b3993d46ee4c67e4c53ee64ce83f02f632498fe4b92`.
Same12 exposed questions/sources/gold/model as the earlier atomic pilots.
Question-only reasoning selector1024 tokens, source binder256 nonreasoning;
shared60s per case, zero retries,600s outer deadline. No LM Studio service or
remote inference. No further capture was attempted.

FAIL: strict9/12,value11/12,source/proof12/12,ordered2/2. All24 actual requests
have matching starts/terminals/replies,0 faults. Worker reaped, watchdog did not
expire. Outer231.066s, summed request duration per case median18.148s, nearest-rank
p9525.411s. These request sums exclude validation/startup/cleanup and local
interphase work. Prompt17856/completion2487 tokens; both phases included.

All three failures differ from an allowed exact query only in traversal:

| Case | Observed | Required | Value |
|---|---|---|---|
| clipped-terminal-unknown | children | list_items | coincidentally correct UNKNOWN |
| range-count | descendants | children | coincidentally correct2 |
| middle-positive | children | list_items | wrong UNKNOWN instead of Lantern |

The executor preserved the selected operation in all12 cases. That does not
qualify the whole intent: traversal remains source-binder controlled. Correct
values from wrong queries remain failures. A source/proof success certifies the
delivered ranges, not semantic use of those ranges.

Descriptive comparison on matching exposed12: nonreasoning atomic7→9, four gains
and two losses (clipped-terminal-unknown,middle-positive). The failed reasoning
source pilot1→9 had nine no-reply refusals and cannot establish a model-accuracy
or causal improvement. This two-phase pilot is slower overall than the earlier
126.527s atomic pilot; treatment and work differ, so no causal speed claim.
No independent memory benefit, full68/full7/C1/C2 activation or completed repair.

Next boundary: preserve requested traversal semantics separately from source
binding. Distinguish semantic list membership from literal tree children, and
direct from recursive membership with intervening nested controls. A future
intervention must be explicitly specified and counterfactually tested before
another registered run. Do not patch these three answers, auto-correct queries
from gold, silently broaden child traversal, increase budgets or repeat this
registration. Keep original failure denominators and no-loss gate.

Model-free replay:

```sh
python3 -B -O -m evals.longmemeval_v2.reader_replay --output evals/longmemeval_v2/results/2026-11-28-intent-first-source-pilot
python3 -B -m evals.longmemeval_v2.results.2026-11-28-intent-first-source-pilot.analyze_capture
```

Normal/optimized archived replay agree exactly. `pilot-result.json` is rederived
exactly by the analysis command; original live report equals the frozen grader.
Portable implementation tests:388 run,11 skipped,0 failures; focused optimized23/23.
No new Rust code or Rust verification in this reader slice. Earlier extraction
measurements and open ontology/detection issues remain unchanged.
