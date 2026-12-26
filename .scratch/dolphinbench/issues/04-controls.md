# What does history access add over empty memory and simple search?
Type: task
Label: wayfinder:task
Status: resolved
Assignee: like-a-freedom
Blocked by: 01, 02

## Question

Freeze 40 pairs per history without outcomes. Match both arms and record unresolved attempts, latency and token costs. Establish equivalent visibility for the separate lexical control. Require a new budget before live comparisons.

## Answer

The [registered comparison](../../../docs/evals/DOLPHINBENCH_CALIBRATION.md#results) measured history access on 120 exposed pairs. Luna passed 80 assignments with history and two with an empty store. Of 111 fully graded pairs, 78 passed only with history and one only without it. Nine pairs remain unresolved. Keep the 600-task result unchanged.

All 120 paired inputs matched. Across the two arms 1,262 observed responses recorded at least 3,107,005 tokens. Including the 15 unobserved slots, 1,277 of 2,400 permitted responses were accounted for. The authorization is closed. No submission.

The [word-overlap control](../../../docs/evals/DOLPHINBENCH_CALIBRATION.md#separate-lexical-control) passed the scoped visibility checks on a disposable 3.4.0 server. Its task performance remains unknown. Match the actor interface on fresh histories before making any claim about ranking.

Freeze and measurement work landed in `d1dcfc74` through `ccbf48d7`. Two follow-ups hardened offline partial usage accounting through `4c10c730`. Both review rounds and offline grade replays are complete. [Outcomes and costs](../../../docs/evals/dolphinbench-calibration-2026-12-27-results.csv) landed in `29942532`.
