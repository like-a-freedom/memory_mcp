# Incumbent Build & Baseline Fingerprints (2026-12-13)

Pinned before any handler, schema, or catalog edits on branch `feat/agent-memory-interface` (base commit `c67953d5`, planning baseline `6fee1ec8`).

The [older catalog diagnostic](AGENT_MEMORY_CATALOG_2026-12-13.json)
used a different stdio executable. Keep it separate from these hashes.
See [catalog verification](AGENT_MEMORY_CATALOG_2026-12-16.md#fingerprints)
for the scope of the later measurements.

## Toolchain & Lockfile

- `rustc`: `1.100.1 (20ddd0171 2026-11-25)`
- `cargo`: `1.100.1 (3acc79c0c 2026-11-05)`
- `Cargo.lock` SHA-256: `00b6d5d49463c6d1182fca5ad51ef58f7ff104342fa3bcdf213a916a2fc09c79`
- Package version: `memory_mcp 2.1.5`

## Build Commands

- Local stdio (debug): `cargo gc build -p memory_mcp --locked`
- Local stdio (release): `cargo gc build -p memory_mcp --locked --release`
- HTTP SaaS (debug): `cargo gc build -p memory_mcp --locked --features streamable-http --bin memory_mcp_http`
- HTTP SaaS (release): `cargo gc build -p memory_mcp --locked --release --features streamable-http --bin memory_mcp_http`
- Eval harness (debug): `cargo gc build -p eval-harness --locked --bin memory-eval`

## Pinned Debug Binaries (`target/debug/`)

| Binary | SHA-256 |
|---|---|
| `memory_mcp` | `d92dc21f4f9ec8ad99c5e66234f20f6ff260522ac2f6500a06e9196057ecedc4` |
| `memory_mcp_http` | `bfc7c0fc35fa56b2f542c52514c9c67373e2a2a08c5ecc4e906217b8518c189` |
| `memory-eval` | `cf5d0303e991444b5f4d553995b5815715101df9bba4d66eae7bf2f97fb2ab18` |

## Model Manifests & Corpora

| Asset | Revision / Digest |
|---|---|
| `evals/models/mmarco-minilm.json` | `1427fd652930e4ba29e8149678df786c240d8825` (`sha256: 806156102623f5f08e92156da971ae392fe4941fec7044f6c300888542e81d0b`) |
| `evals/models/multilingual-e5-small.json` | `614241f622f53c4eeff9890bdc4f31cfecc418b3` (`sha256: 08ab7a7232ac5d712f4f2ce00d3c20dace52fcb8892f0985ae6e1723a79b6dda`) |
| `evals/models/qwen3-reranker-q8.json` | `6727da811d2cc45b078b744bffaaab122a0691da` (`sha256: 05e54eae9c38a0970ccd0202dbb18aefef53d6787885bb8dee8fa3416f0352a3`) |
| `evals/models/qwen3-reranker.json` | `e61197ed45024b0ed8a2d74b80b4d909f1255473` (`sha256: bc2d4e7b634ece76728b5215706a8a14f270b68c0088df78e3a93bb83276fa9f`) |
| Corpora aggregate (`evals/{corpora,longmemeval_v2,memory_outcomes}`, depth 2) | `sha256: d828e35a531df235b4fc2f5cf0bc7bb1fbf267a4bbe7fd3999985faf52f864c3` |

## Baseline Verification

- `cargo gc test -p memory_mcp --locked --test agent_memory_lifecycle_release_gate`: `6 passed; 0 failed; 1 ignored`
- `cargo gc test -p memory_mcp --locked --test stdio_source_authority -- --test-threads=4`: `23 passed; 0 failed; 4 ignored` (`--test-threads=4` prevents concurrent embedded SurrealKV startup contention from tripping the 30s channel timeout).
