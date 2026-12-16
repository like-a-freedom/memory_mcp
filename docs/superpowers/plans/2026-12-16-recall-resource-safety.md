# Recall under memory pressure

## Evidence and scope

On 16 December, two malformed calls failed validation. A valid topical
search took 60.5 seconds and logged a database timeout. During the incident
SurrealDB approached its 512 MiB RAM limit and accounted for 472,319 of
473,322 major page faults over seven minutes. The exact production statement
and its execution plan were not captured. Do not replay it on production.

## Delivery order

1. **P1, independent contract fix.** Test wrong types over MCP. Name the
   offending field, show string syntax in discovery and align bundled guides.
2. **P0, stop amplification.** Bound expensive reads on the database side.
   Prevent resubmission after a client timeout. Keep write semantics and
   transaction conflict handling intact. Report timeouts without SQL or user data.
3. **P0, bound intermediate data.** Avoid materializing token arrays across
   all matching observations. Preserve the visibility and withdrawal checks,
   global ranking, evidence semantics, pinned view and late high-value matches.
   Do not truncate arbitrary rows before authorization.
4. **P1, qualify.** Exercise the public contract and adapter on controlled
   failures. Compare identical broad, selective and empty searches on synthetic
   long histories in disposable SurrealDB 4.1.0 at 512 MiB. Check result parity,
   elapsed time, memory pressure and cleanup. Keep legacy suites unchanged.
5. **P0, capacity decision.** Use measured peak and host headroom to decide
   whether to raise the database budget or add RAM. Reserve memory for MCP,
   the kernel and neighbouring workloads. Require an isolated sizing trial
   with no OOM or sustained swapping before recommending deployment.

No production writes, configuration changes, paid evaluations or release.

## Local verification, 16 December 2026

Steps 1–4 implemented. Step 5 completed for synthetic reads only. Keep the
current production setting pending representative concurrent measurements.
No live database contents were used. No rollout was attempted.

* `62df1f49` reports invalid hint types and updates discovery and guidance.
* `697bf922` exposes typed terminal deadlines and sanitized log events.
* `f153253a` and `83728304` apply the single-submission policy and 20 s
  statement deadline to ranked reads. A nested statement exceeding a 5 ms
  deadline returned a typed timeout over WebSocket and the next read succeeded.
* `8d473c1f` and `83728304` reduce expanded tokens within each row.
  Compact candidate metadata still grows with the number of matches.
* `79c83ef6` bounds prerequisite waits. With the disposable database paused,
  v3.2.1 returned `unavailable` after 60.207 s. The revised MCP returned
  `database_timeout` after 30.001 s without a retry and recovered after resume.

The v3.2.1 control lost the database to OOM during the broad read at 512 MiB.
With only the topical query optimized, the descriptive fallback still killed
the container. Both paths passed after the second change. The local no-swap
test differs from the original VPS, where swap was available and no OOM
kill occurred.

| Final build, one run per limit | 512 MiB | 768 MiB |
| --- | ---: | ---: |
| Broad hints | 4,630 ms | 4,914 ms |
| Strict miss with fallback | 3,092 ms | 2,316 ms |
| Required identifier with hints | 116 ms | 74 ms |
| Absent topic | 54 ms | 46 ms |
| OOM kills | 0 | 0 |

All four cases used the same deterministic fixture, with fresh storage per
run. The first three retained the oldest, strongest source. The timings are
single local observations. They cannot establish production latency or
justify a larger container allocation. Before any deployment decision,
measure peak usage, concurrency, timeout rates and host swap under a
representative isolated workload. A production rollout requires separate
authorization.
