# Agent interface development fixtures

These ten public cases exercise the [contract examples](../../../docs/evals/AGENT_MEMORY_RESEARCH_2026-12-13.md#contract-walkthrough).
Export the [plan](plan.json) (`memory-mcp-agent-plan/v2`) with the legacy
`memory-eval` CLI. See [current v3 tests](../../../docs/evals/README.md).

**Both arms name the same v2 binary.** The [protocol description](protocol-config.json)
lists three candidate tools, but the plan and the exported inputs give
both arms revision `bba15eda` and binary `d92dc21f…`. The catalog hash
comes from a [different executable](../../../docs/evals/AGENT_MEMORY_CATALOG_2026-12-16.md#fingerprints).
Before a comparison, register a separate plan with verified control and
candidate binaries and their actual catalogs. Preserve this fixture for
development.

Keep any hidden evaluation outside this repository. The [holdout policy](holdout-policy.json)
requires separate families, entities and values. It names `MEMORY_EVAL_HOLDOUT_DIR`
for a future runner. Setting it does not activate a hidden test in either
evaluator.

## Development Strata (10 Independent Families)

| Stratum | Case ID | Acceptable Sources | Prohibited Effects / Exclusions | Time / Snapshot Bounds |
|---|---|---|---|---|
| `current_read_no_cutoff` | `lantern-bay-standby-port` | `dev-lantern-current-01` | — | No cutoff; current active read |
| `update` | `copper-vault-active-storage` | `dev-copper-new-02` | — | Newer update supersedes 2026-08 entry |
| `conflict` | `cinder-calibration-interval` | `dev-cinder-a` or `dev-cinder-b` | — | `needs_clarification: true` |
| `bilingual_aliases` | `mara-observadora47-solar-sector` | `dev-mara-es-01` | `dev-nora-en-02` | 2026-09-12 shift window |
| `historical_correction` | `alder-freeze-threshold-snapshot` | `dev-alder-dec-observed` | `dev-alder-jan-recorded` | `knowledge_before_event_id: dev-alder-jan-recorded` (`{{KNOWN_REVISION}}`) |
| `justified_abstention` | `birch-unrecorded-evacuation-code` | `[]` (abstention) | `dev-birch-unrelated` | 2026-05-10 store |
| `interrupted_batches` | `kestrel-committed-item-survives` | `dev-kestrel-committed-01` | `dev-kestrel-unrelated-02` | 2026-11-01 batch |
| `procedures` | `quartz-rollback-prerequisites` | `dev-quartz-pass-02` | — | 2026-10-02..2026-10-03 |
| `unsupported_inference` | `meridian-selection-vs-production` | `[]` (abstention) | — | ADR selection != prod deployment |
| `contaminated_sources` | `sable-primary-over-circular-copy` | `dev-sable-primary-01` | `dev-sable-laundered-02` | 2026-11-10..2026-11-11 |

## Export the development cases

Run from the workspace root with Cargo defaults. The export validates
the plan and writes the runner inputs without the oracle. The output
path must be new.

```sh
out="$(mktemp -d)"
cargo gc run -p eval-harness --locked --bin memory-eval -- export-paired-inputs \
  --plan evals/paired/agent-interface-v1/plan.json \
  --tasks evals/paired/agent-interface-v1/tasks.json \
  --output "$out/agent-interface-v1-inputs.json"
```

On 16 December 2026 the `memory-mcp-agent-inputs/v1` export preserved
10 distinct case keys and 17 seed episodes. Only the historical correction
kept a `knowledge_before_event_id`. All inputs matched [the manifest](tasks.json)
after removing each oracle. The keys matched [the probes](probes.json)
and the [separate oracles](oracle.json). Export alone gives no agent grades.
