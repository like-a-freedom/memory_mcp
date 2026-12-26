# Can new paired studies use the same semantic judge as the full run?
Type: task
Label: wayfinder:task
Status: resolved
Assignee: like-a-freedom

## Question

Freeze the actor and judge for both arms. Reject substitutions before inference and during verification. Preserve historical schedules and grades. Demonstrate with offline tests and review.

## Answer

Yes. Commit `884e2aba` pins GPT-6 Luna at low effort and GPT-6.1 Terra for new history-versus-empty and server comparisons. Both arms use the same dated prompt. The grader rejects a different judge, an altered prompt or a conflicting runtime. Older Luna pairs are replay-only. The deterministic control still requires no judge.

Offline checks on 27 December 2026

- The [memory preview](../../../docs/evals/DOLPHINBENCH_LOCAL.md#paired-calibration-without-model-calls) used the original 3.4.0 binary and stores. A separate server preview inspected two distinct binaries on temporary empty databases. Both selected the same 120 tasks, 40 per history, and reported Luna and Terra. SHA-256 of the sorted-key JSON task list was `6208dfbdf2e0170a1948702d733076912cd87a1bb0d29a687d0cf42bb23004ab`. No attempts were started.
- Replay of the [full run](../../../docs/evals/DOLPHINBENCH_FULL_RESULTS.md) verified 600 assignments, 317 passes and 541 Terra responses. The grade file was unchanged, SHA-256 `512a4a1e5e295e3e40f4e72b3d8c26b2050d6003c643a2aff0e776c8da0f3d75`.
- Both CLIs (`fc8677b9` and `884e2aba`) produced identical output and grade bytes on three synthetic legacy pairs with one tool limit and five unstarted attempts. A separate offline test replayed a synthetic Luna verdict. No completed historical Luna pair archive was available locally.
- 202 targeted tests passed. Ruff checks and formatting passed. Independent reviews of the protocol and project standards found no blocking defects.

All tasks have prior exposure. This establishes comparability of model settings for calibration. It gives no new task results or estimate of memory's contribution.
