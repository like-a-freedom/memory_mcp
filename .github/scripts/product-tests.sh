#!/usr/bin/env bash
# Keep new integration targets in CI by default. libtest filters alone cannot
# exclude a binary by name and would still compile and link every target.
set -euo pipefail

profile=$1
shift
features=(--features fs-watch,mcp-apps,streamable-http,test-fixtures)
case "$profile" in
  default) scope=(--workspace --exclude eval-harness) ;;
  optional) scope=(-p memory_mcp "${features[@]}") ;;
  manual) scope=(-p memory_mcp) ;;
  *) exit 2 ;;
esac

targets=$(cargo metadata --no-deps --format-version 1 --locked |
  jq -er --arg profile "$profile" '
    .packages[] | select(.name == "memory_mcp" or ($profile == "default" and .name != "eval-harness"))
    | .targets[] | select(.kind == ["test"]) | .name')
regular=()
serial=()
extended=()
while IFS= read -r target; do
  case "$target" in
    tools_e2e|agent_evidence|claim_reconciliation_e2e|assemble_context_reconciliation|assemble_context_supersession_ranking|longmem_acceptance)
      if [[ $profile == default ]]; then
        serial+=(--test "$target")
      else
        regular+=(--test "$target")
      fi ;;
    fs_watch_process_disabled|release_binary_fs_watch) continue ;; # separate builds
    fs_watch_*|prometheus_fs_watch_metrics|stdio_source_authority)
      extended+=(--test "$target") ;;
    *) regular+=(--test "$target") ;;
  esac
done <<< "$targets"

if [[ $profile == manual ]]; then
  cargo test -p memory_mcp --locked "${extended[@]}" -- --test-threads=1 "$@"
  cargo test -p memory_mcp --locked "${features[@]}" "${extended[@]}" -- --test-threads=1 "$@"
  cargo test -p memory_mcp --locked --no-default-features --test fs_watch_process_disabled -- --test-threads=1 "$@"
elif [[ $profile == default ]]; then
  cargo test "${scope[@]}" --locked --lib --bins "${regular[@]}" -- "$@"
  # Isolate stdio startup and the embedded claim fixtures that assert
  # immediate reconciliation within the production inline time budget.
  cargo test -p memory_mcp --locked "${serial[@]}" -- --test-threads=1 "$@"
else
  # The HTTP suite uses embedded databases with bounded startup deadlines.
  cargo test "${scope[@]}" --locked --lib --bins "${regular[@]}" -- --test-threads=1 "$@"
  cargo test -p memory_mcp --locked "${features[@]}" --test stdio_source_authority -- --test-threads=1 --exact \
      modern_stdio_skill_manifests_match_served_resources \
      stdio_grants_read_only_filters_discovery_and_refuses_direct_mutation \
      operator_stdio_is_separate_from_agent_routes \
      stdio_remember_preserves_path_and_url_without_reading_or_fetching_them "$@"
fi
