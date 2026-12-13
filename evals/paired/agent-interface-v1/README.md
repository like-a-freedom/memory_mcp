# Agent Interface Evaluation Development Fixtures (`agent-interface-v1`)

Development-only paired evaluation manifest, oracle, independent probes, provider profiles, and plan derived from the [contract walkthrough](../../docs/evals/AGENT_MEMORY_RESEARCH_2026-12-13.md#contract-walkthrough).

## Separation of Hidden Holdout

- Repository files in `evals/paired/agent-interface-v1/` contain **development pilot cases only**.
- Hidden holdout histories, oracles, and independent probes live strictly outside the repository (referenced at runtime via `MEMORY_EVAL_HOLDOUT_DIR`, see `holdout-policy.json`) and use disjoint families, entities, and target values.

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

## Verification Commands

Validate plan and export oracle-free runner inputs:

```sh
cargo gc run -p eval-harness --locked --bin memory-eval -- export-paired-inputs \
  --plan evals/paired/agent-interface-v1/plan.json \
  --tasks evals/paired/agent-interface-v1/tasks.json \
  --output /tmp/agent-interface-v1-inputs.json
```
