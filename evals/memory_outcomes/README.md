# Source-backed memory outcome replay

This small stdlib-only grader measures evidence availability after public ingest → extract → recall. It does not score a final agent answer or require a NER label. No model server, API key or vendor harness is needed. Python replay is portable; native captures in this qualification ran only on Apple Silicon.

```sh
python3 -m unittest discover -s evals/memory_outcomes -p 'test_*.py'
python3 -O -m unittest discover -s evals/memory_outcomes -p 'test_*.py'
python3 evals/memory_outcomes/grading.py \
  evals/results/memory-identity-outcomes-2026-11-29/challenge-registration.json \
  evals/results/memory-identity-outcomes-2026-11-29/candidate-quantity.jsonl
cargo test -p eval-harness --test memory_source_recall --locked
```

The CLI exits 0 only when every scheduled probe passes; quality failures, invalid observations and malformed/tampered journals exit nonzero. Supply the independent registration, not an oracle extracted from the response. Duplicate trials, wrong episodes and missing fixture/call outputs cannot improve the score. Quotes are checked against their own ingested sources. The complete short expected sentence must be present in the required episode's delivered quote. Different content paraphrases and NER types are permitted. This restricted literal oracle is not suitable for arbitrary long-form answer semantics.

For a native capture, set `MEMORY_IDENTITY_REGISTRATION` and `MEMORY_IDENTITY_CAPTURE` to absolute paths and run `cargo test -p eval-harness --test memory_identity_outcome_observation --locked -- --ignored --exact observe_source_backed_memory_outcomes` under an outer process deadline. Each public call has a 20-second timeout. The destination must be new. The accepted v2 capture uses current read time; replay is deterministic, but native recapture is time-bound. The attempted v3 snapshot is rejected: its cutoff precedes server-owned transaction time and its legacy `t_ingested` input is ignored. Do not use v3 as a positive fixture. Preserve every failed journal and original scheduled denominator.

See [results, interpretation and remaining tasks](../../docs/evals/MEMORY_SOURCE_OUTCOMES_2026-11-29.md).
