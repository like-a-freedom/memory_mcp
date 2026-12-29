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
extended=()
while IFS= read -r target; do
  case "$target" in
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
else
  # The embedded fixtures share CPU with immediate claim reconciliation
  # and bounded HTTP startup. Keep both profiles under the same policy.
  cargo test "${scope[@]}" --locked --lib --bins "${regular[@]}" -- --test-threads=1 "$@"
fi
if [[ $profile == optional ]]; then
  cargo test -p memory_mcp --locked "${features[@]}" \
      --test stdio_source_authority --test fs_watch_integration --test fs_watch_queue_gauge \
      -- --test-threads=1 --exact \
      modern_stdio_skill_manifests_match_served_resources \
      modern_stdio_discovers_and_reads_skills_without_a_handshake \
      modern_stdio_app_session_resource_lifecycle \
      modern_stdio_remember_validation_is_a_tool_error \
      agent_stdio_does_not_offer_subscriptions \
      stdio_grants_read_only_filters_discovery_and_refuses_direct_mutation \
      operator_stdio_is_separate_from_agent_routes \
      operator_stdio_advertises_success_and_error_output_variants \
      modern_stdio_missing_app_session_reports_tool_error \
      operator_stdio_malformed_arguments_have_structured_error \
      stdio_remember_preserves_path_and_url_without_reading_or_fetching_them \
      runtime_recovers_a_lease_that_expires_after_startup \
      reclaimed_revision_rejects_the_previous_claim_even_for_same_worker \
      queue_depth_counts_only_discovered_revisions \
      queue_gauge_tracks_runtime_backlog_after_processing "$@"
fi
