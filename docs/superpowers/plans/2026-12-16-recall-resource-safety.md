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
