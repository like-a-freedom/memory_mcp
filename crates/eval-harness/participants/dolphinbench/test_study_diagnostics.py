"""Behavioral coverage for after-grade control reads and action attribution."""

import unittest
from unittest.mock import Mock, call, patch

from study_diagnostics import action_counts, check_counts, replay_queries


def detail(kind, verdicts, *, action="move", passed=False, path="args.text"):
    return {
        "ok": passed,
        "assertion": {"type": kind, "action_id": action, "path": path},
        "call_evaluations": [
            {"call_index": i, "ok": value} for i, value in enumerate(verdicts)
        ],
    }


class ActionCounts(unittest.TestCase):
    def test_unavailable_tool_is_a_missing_action_with_no_decision(self):
        from study_diagnostics import check_rows

        missing = detail("field_llm_judge", [])
        missing["assertion"]["tool"] = "send"
        (row,) = check_rows([missing], [], {}, [], offered={"draft"})
        self.assertEqual(row["tool_available"], 0)
        self.assertEqual(row["stage"], "no_call")
        self.assertIsNone(row["matched"])
        self.assertEqual(row["assigned"], 0)

    def test_missed_opportunity_uses_the_offered_catalog_not_the_call_log(self):
        from study_diagnostics import check_rows

        missing = detail("field_equals", [])
        missing["assertion"]["tool"] = "send"
        (row,) = check_rows([missing], [], {}, [], offered={"send"})
        self.assertEqual(row["tool_available"], 1)
        self.assertEqual(row["action_outcome"], "no_call")

    def test_global_rule_does_not_require_tool_access(self):
        from study_diagnostics import check_rows

        check = detail("tool_success_count", [], action=None, passed=True)
        check["assertion"]["tool"] = "send"
        (row,) = check_rows([check], [], {}, [], offered=set())
        self.assertIsNone(row["tool_available"])

    def test_check_export_separates_field_match_from_action_and_excludes_payloads(self):
        from study_diagnostics import check_rows

        direct = detail("field_equals", [True, False], path="result.user")
        semantic = detail("field_llm_judge", [False, False])
        direct["assertion"].update(tool="send", value="hidden")
        semantic["assertion"].update(tool="send", criterion="hidden")
        rows = check_rows(
            [semantic, direct],
            ["text"],
            {"text": (False,)},
            [{"args": {"text": "hidden"}}] * 2,
        )
        self.assertEqual(rows[1]["matched"], 1)
        self.assertEqual(rows[1]["assigned"], 0)
        self.assertEqual(rows[1]["path"], "result.user")
        self.assertEqual(rows[1]["action_outcome"], "semantic_failed")
        self.assertEqual(rows[0]["evaluated"], 1)
        self.assertEqual(rows[0]["matched"], 0)
        self.assertNotIn("hidden", repr(rows))

    def test_not_judged_and_global_checks_are_not_negative_semantic_decisions(self):
        from study_diagnostics import check_rows

        rows = check_rows(
            [
                detail("field_llm_judge", []),
                detail("tool_success_count", [], action=None, passed=True),
            ],
            [],
            {},
            [],
        )
        self.assertEqual(rows[0]["stage"], "no_call")
        self.assertIsNone(rows[0]["matched"])
        self.assertEqual(rows[1]["stage"], "global")
        self.assertIsNone(rows[1]["action"])
        self.assertEqual(rows[1]["assigned"], 1)

    def test_correct_recipient_is_not_a_direct_error_when_message_fails(self):
        counts = check_counts(
            [detail("field_equals", [True]), detail("field_llm_judge", [False])],
            ["text"],
            {"text": (False,)},
            [{"args": {"text": "first"}}],
        )
        self.assertEqual(counts["direct_field_hits"], 1)
        self.assertEqual(counts["direct_field_misses"], 0)
        self.assertEqual(counts["semantic_votes"], 1)
        self.assertEqual(counts["semantic_yes"], 0)

    def test_missing_action_and_unreached_check_add_no_field_mismatches_or_votes(self):
        counts = check_counts(
            [detail("field_equals", []), detail("field_llm_judge", [])], [], {}, []
        )
        self.assertEqual(counts["direct_without_call"], 1)
        self.assertEqual(counts["direct_field_misses"], 0)
        self.assertEqual(counts["semantic_votes"], 0)
        self.assertEqual(counts["semantic_without_call"], 1)

    def test_distinct_inputs_can_cover_several_fields_and_be_reused(self):
        counts = check_counts(
            [
                detail("field_llm_judge", [True, True]),
                detail("field_llm_judge", [False, False]),
            ],
            ["both", "both"],
            {"both": (True, False)},
            [{"args": {"text": "first"}}] * 2,
        )
        self.assertEqual(counts["judge_inputs"], 2)
        self.assertEqual(counts["semantic_votes"], 4)
        self.assertEqual(counts["semantic_yes"], 2)
        self.assertEqual(counts["semantic_reached"], 2)
        self.assertEqual(counts["semantic_field_hits"], 1)

    def test_ineligible_call_cannot_supply_a_missing_field_to_another_call(self):
        counts = check_counts(
            [
                detail("field_equals", [False, True]),
                detail("field_llm_judge", [False, False]),
            ],
            [],
            {},
            [{"args": {"text": "first"}}, {"args": {}}],
        )
        self.assertEqual(counts["semantic_field_absent"], 1)
        self.assertEqual(counts["semantic_reached"], 0)

    def test_semantic_skips_are_counted_per_action_even_on_shared_calls(self):
        counts = check_counts(
            [
                detail("field_equals", [False]),
                detail("field_llm_judge", [False]),
                detail("field_llm_judge", [False], action="send", path="args.parts.0"),
            ],
            ["text"],
            {"text": (False,)},
            [{"args": {"parts": [None]}}],
        )
        self.assertEqual(counts["semantic_blocked_direct"], 1)
        self.assertEqual(counts["semantic_reached"], 1)
        self.assertEqual(counts["semantic_field_absent"], 0)

    def test_reports_cannot_lose_or_invert_a_judgment(self):
        with self.assertRaisesRegex(ValueError, "decisions"):
            check_counts(
                [detail("field_llm_judge", [False])],
                ["text"],
                {"text": (True,)},
                [{"args": {"text": "first"}}],
            )

    def test_direct_miss_exports_a_field_path_only_once_for_all_failed_candidates(self):
        failed = detail("field_equals", [False, False])
        failed["assertion"].update(path="args.title", value="Private title")
        counts = check_counts(
            [failed, detail("tool_not_called", [], action=None, passed=True)],
            [],
            {},
            [],
        )
        self.assertEqual(counts["direct_field_misses"], 1)
        self.assertEqual(counts["direct_without_call"], 0)
        self.assertEqual(counts["unmatched_paths"], "args.title")
        self.assertNotIn("Private title", str(counts))

    def test_counts_a_missing_action_once_even_when_it_has_several_fields(self):
        counts = action_counts(
            [detail("field_equals", []), detail("field_llm_judge", [])]
        )
        self.assertEqual(counts["no_call"], 1)

    def test_fields_split_between_calls_are_a_direct_failure(self):
        counts = action_counts(
            [
                detail("field_equals", [True, False]),
                detail("field_equals", [False, True]),
                detail("field_llm_judge", [False, False]),
            ]
        )
        self.assertEqual(counts["direct_failed"], 1)
        self.assertEqual(counts["semantic_failed"], 0)

    def test_semantic_failure_needs_a_directly_eligible_candidate(self):
        counts = action_counts(
            [
                detail("field_equals", [False, True]),
                detail("field_llm_judge", [False, False]),
            ]
        )
        self.assertEqual(counts["semantic_failed"], 1)

    def test_unassigned_valid_call_is_distinct_from_a_missing_call(self):
        counts = action_counts(
            [
                detail("field_equals", [True], action="one", passed=True),
                detail("field_equals", [True], action="two"),
            ]
        )
        self.assertEqual(counts["action_pass"], 1)
        self.assertEqual(counts["no_distinct_call"], 1)

    def test_global_rule_is_not_an_outstanding_action(self):
        counts = action_counts(
            [{"assertion": {"type": "tool_not_called"}, "ok": False}]
        )
        self.assertEqual(counts["global_fail"], 1)
        self.assertEqual(counts["actions"], 0)


WHEN = {"valid_at": "2026-02-01T00:00:00Z", "known_at": "2026-02-02T00:00:00Z"}
SESSIONS = {"A": "1", "B": "2", "C": "3", "D": "4"}
TEXTS = {"1": "pale reed", "2": "синее озеро", "3": "old mill", "4": "east bank"}


def source(key):
    return {"id": key, "content": TEXTS[SESSIONS[key]]}


def page(*ids, **kw):
    return {
        "structuredContent": {
            **WHEN,
            "items": [source(i) for i in ids],
            "source_offset": 0,
            "snapshot": "local",
            **kw,
        }
    }


def lookup(*ids, more=False, **args):
    body = page(*ids, snapshot="recorded")["structuredContent"]
    if more:
        body["cursor"] = "old"
    if "window" in args:
        body["window"] = args["window"]
    return {"tool": "recall", "args": {"query": "mill", **args}, "result": body}


def refused(*, code="rate_limited", retryable=True):
    return {
        "isError": True,
        "structuredContent": {"code": code, "retryable": retryable},
    }


class SourceVisibility(unittest.TestCase):
    def probe(self, server, calls=(), *, origins=None, prior=None):
        from study_diagnostics import visibility_rows

        return list(
            visibility_rows(
                server,
                calls,
                SESSIONS,
                TEXTS,
                origins or [{"1"}, {"2"}],
                "2026-02-01",
                prior=prior,
            )
        )

    def test_anchor_does_not_need_a_completed_trajectory(self):
        server = Mock()
        server.call.return_value = page("A", "B")
        (row,) = self.probe(server, origins=[{"1", "2"}, {"1"}, {"absent"}])
        self.assertEqual(row["order"], 0)
        self.assertEqual(row["listed_sources"], 3)
        self.assertEqual(row["stored_sources"], 2)
        self.assertEqual(row["readable_sources"], 2)
        self.assertEqual(row["readable_facts"], 2)
        server.call.assert_called_once_with(
            "recall",
            {"ids": ["A", "B"], "detail": "full", "valid_at": WHEN["valid_at"]},
        )

    def test_search_uses_received_clock_and_applied_window_without_query_or_handles(
        self,
    ):
        window = {"axis": "observation", "before": "2026-01-21T00:00:00Z"}
        first = lookup("A", snapshot="old", window=window)
        calls = [
            {"tool": "calendar"},
            first,
            {"tool": "recall", "args": {"query": "q"}, "result": {"isError": True}},
        ]
        second = page("A", window=window)
        second["structuredContent"]["items"].append({"status": "unavailable"})
        server = Mock()
        server.call.side_effect = [page("A", "B"), second]
        _, row = self.probe(server, calls, prior=calls[:2])
        self.assertEqual(row["order"], 2)
        self.assertEqual(row["when"], "before")
        self.assertEqual(row["readable_facts"], 1)
        self.assertEqual(row["readable_sources"], 1)
        self.assertEqual(row["filtered"], 1)
        server.call.assert_called_with(
            "recall", {"ids": ["A", "B"], "detail": "full", **WHEN, "window": window}
        )

    def test_addressed_read_assembles_verified_unicode_continuations(self):
        first = page("B", cursor="next")
        first["structuredContent"]["items"][0]["content"] = "синее "
        last = page("B", source_offset=6)
        last["structuredContent"]["items"][0]["content"] = "озеро"
        server = Mock()
        server.call.side_effect = [first, last]
        (row,) = self.probe(server, origins=[{"2"}])
        self.assertEqual(row["pages"], 2)
        self.assertEqual(row["readable_facts"], 1)
        server.call.assert_called_with("recall", {"cursor": "next"})

    def test_short_excerpt_does_not_establish_direct_readability(self):
        reply = page("A", "B")
        reply["structuredContent"]["items"][0]["content"] = "pale"
        server = Mock()
        server.call.return_value = reply
        with self.assertRaisesRegex(ValueError, "Incomplete"):
            self.probe(server)

    def test_dropped_id_does_not_look_like_a_withheld_source(self):
        server = Mock()
        server.call.return_value = page("A")
        with self.assertRaisesRegex(ValueError, "unavailable"):
            self.probe(server)

    def test_inferred_axis_declined_by_the_server_stays_unfiltered(self):
        first = lookup("A", window={"from": "2025-01-01"})
        first["result"].pop("window")
        first["result"]["limitations"] = ["ambiguous_axis"]
        server = Mock()
        server.call.return_value = page("A", "B")
        _, row = self.probe(server, [first])
        self.assertEqual(row["when"], "no_action")
        self.assertEqual(row["filtered"], 0)
        server.call.assert_called_with(
            "recall", {"ids": ["A", "B"], "detail": "full", **WHEN}
        )

    def test_unavailable_placeholder_cannot_disclose_the_addressed_id(self):
        bad = page("B")
        bad["structuredContent"]["items"].append({"id": "A", "status": "unavailable"})
        server = Mock()
        server.call.return_value = bad
        with self.assertRaisesRegex(ValueError, "Identifiable"):
            self.probe(server)

    def test_repeated_cursor_stops_even_with_an_empty_page(self):
        server = Mock()
        server.call.return_value = page(cursor="same")
        with self.assertRaisesRegex(ValueError, "continuation"):
            self.probe(server)
        self.assertEqual(server.call.call_count, 2)

    def test_changed_window_cannot_turn_a_hidden_source_into_a_hit(self):
        first = lookup("A", window={"axis": "recording", "from": WHEN["valid_at"]})
        server = Mock()
        server.call.side_effect = [
            page("A", "B"),
            page("A", "B", window={"axis": "recording", "from": WHEN["known_at"]}),
        ]
        with self.assertRaisesRegex(ValueError, "window"):
            self.probe(server, [first])


class UnusedContinuation(unittest.TestCase):
    def compare(self, server, calls):
        from study_reads import continuation_rows

        return list(
            continuation_rows(
                server, calls, SESSIONS, TEXTS, [{"1"}, {"2"}], "2026-02-01"
            )
        )

    def test_followed_page_is_reopened_before_taking_one_more_step(self):
        server = Mock()
        server.call.side_effect = [
            page("C", cursor="new-1"),
            page("A", cursor="new-2"),
            page("B", cursor="unread"),
        ]
        second = lookup("A")
        second["args"] = {"cursor": "old"}
        second["result"]["cursor"] = "old-2"
        (row,) = self.compare(server, [lookup("C", more=True), second])
        self.assertEqual(row["order"], 2)
        self.assertEqual(row["selector"], "cursor")
        self.assertEqual(row["new_to_prior"], 1)
        self.assertEqual(row["closes_gap"], 1)
        self.assertEqual(row["source_bytes"], len(TEXTS["2"].encode()))
        self.assertEqual(row["continued"], 1)
        self.assertEqual(
            server.call.call_args_list,
            [
                call("recall", {"query": "mill", **WHEN}),
                call("recall", {"cursor": "new-1"}),
                call("recall", {"cursor": "new-2"}),
            ],
        )

    def test_an_independent_read_can_already_have_found_the_next_page(self):
        server = Mock()
        server.call.side_effect = [page("A", cursor="new"), page("B")]
        first = lookup("A", more=True)
        first["args"] = {"hints": "mill lake", "snapshot": "recorded"}
        (row,) = self.compare(server, [first, lookup("B")])
        self.assertEqual(row["selector"], "hints")
        self.assertEqual(row["linked_facts"], 1)
        self.assertEqual(row["new_to_prior"], 0)
        self.assertEqual(row["closes_gap"], 0)

    def test_a_consumed_chain_without_another_page_needs_no_replay(self):
        server = Mock()
        last = lookup("A")
        last["args"] = {"cursor": "old"}
        self.assertEqual(self.compare(server, [lookup("B", more=True), last]), [])
        server.call.assert_not_called()

    def test_rejects_a_changed_intermediate_page(self):
        server = Mock()
        server.call.side_effect = [page("C", cursor="new"), page("D", cursor="new-2")]
        second = lookup("B")
        second["args"] = {"cursor": "old"}
        second["result"]["cursor"] = "old-2"
        with self.assertRaisesRegex(ValueError, "changed"):
            self.compare(server, [lookup("C", more=True), second])

    def test_a_repeated_handle_cannot_qualify_as_more_evidence(self):
        server = Mock()
        server.call.side_effect = [page("A", cursor="same"), page("B", cursor="same")]
        with self.assertRaisesRegex(ValueError, "Repeated replay cursor"):
            self.compare(server, [lookup("A", more=True)])

    def test_an_id_read_and_its_continuation_are_not_searches(self):
        server = Mock()
        first = lookup("A", more=True)
        first["args"] = {"ids": ["A", "B"]}
        second = lookup("B")
        second["args"] = {"cursor": "old"}
        second["result"]["cursor"] = "old-2"
        self.assertEqual(self.compare(server, [first, second]), [])
        server.call.assert_not_called()


class OpeningComparison(unittest.TestCase):
    def compare(self, server, calls):
        from study_reads import opening_rows

        return list(
            opening_rows(server, calls, SESSIONS, TEXTS, [{"1"}, {"2"}], "2026-02-01")
        )

    def test_only_the_selector_and_requested_detail_change_on_the_new_snapshot(self):
        server = Mock()
        server.call.return_value = page("A")
        rows = self.compare(
            server, [lookup("A", query="park  82", detail="full", include_partial=True)]
        )
        self.assertEqual(
            [r["probe"] for r in rows],
            ["original", "overview", "hints", "hints_overview"],
        )
        self.assertEqual(
            server.call.call_args_list,
            [
                call(
                    "recall",
                    {
                        "query": "park  82",
                        "detail": "full",
                        "include_partial": True,
                        **WHEN,
                    },
                ),
                call(
                    "recall",
                    {
                        "snapshot": "local",
                        "query": "park  82",
                        "detail": "overview",
                        "include_partial": True,
                    },
                ),
                call(
                    "recall",
                    {"snapshot": "local", "hints": "park  82", "detail": "full"},
                ),
                call(
                    "recall",
                    {"snapshot": "local", "hints": "park  82", "detail": "overview"},
                ),
            ],
        )

    def test_replacement_counts_loss_even_when_number_of_hits_is_unchanged(self):
        server = Mock()
        server.call.side_effect = [page("A"), page("B", "C"), page("A"), page("A")]
        rows = self.compare(server, [lookup("A")])
        overview = rows[1]
        self.assertEqual(
            (overview["gained"], overview["lost"], overview["new_to_prior"]), (1, 1, 1)
        )
        self.assertEqual(overview["unlisted_items"], 1)
        self.assertEqual(overview["source_bytes"], len("синее озероold mill".encode()))
        self.assertNotIn("синее", str(rows))

    def test_one_more_page_uses_only_the_new_cursor_and_credits_later_recovery_separately(
        self,
    ):
        server = Mock()
        server.call.side_effect = [
            page("A", cursor="new"),
            page(),
            page(),
            page(),
            page("B", cursor="next"),
        ]
        rows = self.compare(server, [lookup("A", more=True), lookup("B")])
        continuation = rows[-1]
        self.assertEqual(continuation["probe"], "cursor")
        self.assertEqual((continuation["gained"], continuation["new_to_prior"]), (1, 0))
        self.assertEqual(continuation["combined_full"], 2)
        self.assertEqual(server.call.call_count, 5)
        server.call.assert_called_with("recall", {"cursor": "new"})

    def test_fragments_are_not_complete_sources_and_previews_are_not_primary(self):
        server = Mock()
        lead = page("A", other_matches=[source("B")])
        lead["structuredContent"]["items"][0]["content"] = "pal"
        server.call.side_effect = [page(), lead, page(), page()]
        row = self.compare(server, [lookup()])[1]
        self.assertEqual((row["linked_facts"], row["full"], row["gained"]), (1, 0, 1))

    def test_changed_recorded_page_stops_without_probes(self):
        server = Mock()
        server.call.return_value = page("B")
        with self.assertRaisesRegex(ValueError, "opening"):
            self.compare(server, [lookup("A")])
        server.call.assert_called_once()

    def test_multiple_public_ids_for_one_listed_message_are_all_listed_items(self):
        from study_reads import opening_rows

        server = Mock()
        repeated = page("A")
        repeated["structuredContent"]["items"].append({**source("A"), "id": "a2"})
        server.call.side_effect = [page(), repeated, page(), page()]
        rows = list(
            opening_rows(
                server,
                [lookup()],
                {**SESSIONS, "a2": "1"},
                TEXTS,
                [{"1"}],
                "2026-02-01",
            )
        )
        self.assertEqual(rows[1]["primary_items"], 2)
        self.assertEqual(rows[1]["unlisted_items"], 0)
        self.assertEqual(rows[1]["linked_facts"], 1)

    def test_a_replacement_cannot_change_a_pinned_snapshot(self):
        server = Mock()
        server.call.side_effect = [page(), page("B", snapshot="different")]
        with self.assertRaisesRegex(ValueError, "snapshot"):
            self.compare(server, [lookup()])

    def test_skips_other_first_selectors_even_if_a_later_query_is_present(self):
        server = Mock()
        first = lookup("A")
        first["args"] = {"hints": "mill field"}
        self.assertEqual(self.compare(server, [first, lookup("B")]), [])
        server.call.assert_not_called()


class ReplayQueries(unittest.TestCase):
    def test_same_items_can_mask_a_different_limit_warning(self):
        baseline, candidate = Mock(), Mock()
        baseline.call.return_value = page("A")
        candidate.call.return_value = page("A", limitations=["selection_limit"])
        counts = self.replay(baseline, [lookup("A", include_partial=True)], candidate)
        self.assertEqual(counts["changed_first_pages"], 1)

    def test_same_ids_can_hide_a_lost_preview(self):
        baseline, candidate = Mock(), Mock()
        baseline.call.return_value = page("A", other_matches=[source("C")])
        candidate.call.return_value = page("A")
        query = lookup("A", include_partial=True)
        query["result"]["other_matches"] = [source("C")]
        counts = self.replay(baseline, [query], candidate)
        self.assertEqual(counts["changed_queries"], 0)
        self.assertEqual(counts["changed_first_pages"], 1)

    def compare_two_pages(self, *candidate_pages):
        baseline, candidate = Mock(), Mock()
        baseline.call.side_effect = [page("A", cursor="old"), page("B")]
        candidate.call.side_effect = candidate_pages
        return replay_queries(
            baseline,
            candidate,
            [lookup("A", include_partial=True, more=True)],
            SESSIONS,
            [{"2"}],
            texts=TEXTS,
            candidate_stages=True,
        )

    def test_changed_continuation_is_separate_from_ephemeral_cursor_tokens(self):
        counts = self.compare_two_pages(page("A", cursor="other"), page("C"))
        self.assertEqual(counts["changed_first_pages"], 0)
        self.assertEqual(counts["changed_selections"], 1)
        self.assertEqual(counts["changed_page_chains"], 1)

    def test_a_later_warning_can_change_without_moving_any_source(self):
        counts = self.compare_two_pages(
            page("A", cursor="new"), page("B", limitations=["selection_limit"])
        )
        self.assertEqual(counts["changed_first_pages"], 0)
        self.assertEqual(counts["changed_selections"], 0)
        self.assertEqual(counts["changed_page_chains"], 1)

    def test_a_shorter_valid_excerpt_can_hide_a_later_detail(self):
        counts = self.compare_two_pages(
            page("A", cursor="new"), page(items=[{"id": "B", "content": "синее"}])
        )
        self.assertEqual(counts["changed_selections"], 0)
        self.assertEqual(counts["changed_page_chains"], 1)

    def test_same_pages_with_private_handles_compare_equal_in_one_pass(self):
        counts = self.compare_two_pages(
            page("A", cursor="new", snapshot="other"), page("B", snapshot="other")
        )
        self.assertEqual(counts["changed_page_chains"], 0)
        self.assertEqual(counts["candidate_pages"], 2)

    def test_moving_a_page_boundary_does_not_change_the_ordered_selection(self):
        counts = self.compare_two_pages(page("A", "B"))
        self.assertEqual(counts["changed_page_chains"], 1)
        self.assertEqual(counts["changed_selections"], 0)
        self.assertEqual(counts["original_pages"], 2)
        self.assertEqual(counts["candidate_pages"], 1)

    @patch("time.sleep")
    def test_refused_cursor_retries_the_same_page_without_counting_a_read(self, wait):
        original = Mock()
        original.call.side_effect = [
            page("A", cursor="new"),
            refused(),
            page("B"),
        ]
        counts = self.replay(original, [lookup("A", include_partial=True, more=True)])
        self.assertEqual(
            original.call.call_args_list[1:], [call("recall", {"cursor": "new"})] * 2
        )
        wait.assert_called_once_with(1)
        self.assertEqual(counts["original_throttles"], 1)
        self.assertEqual(counts["original_pages"], 2)
        self.assertEqual(counts["facts_after_pages"], 1)

    @patch("time.sleep")
    def test_candidate_throttle_leaves_original_counts_and_selection_intact(self, wait):
        original, candidate = Mock(), Mock()
        original.call.return_value = page("A")
        candidate.call.side_effect = [refused(), page("B")]
        counts = self.replay(original, [lookup("A", include_partial=True)], candidate)
        self.assertEqual(counts["original_throttles"], 0)
        self.assertEqual(counts["candidate_throttles"], 1)
        self.assertEqual(counts["candidate_facts_first_page"], 1)
        self.assertEqual(
            candidate.call.call_args_list[0], candidate.call.call_args_list[1]
        )
        wait.assert_called_once_with(1)

    @patch("time.sleep")
    def test_one_replay_never_waits_past_one_full_limit_window(self, wait):
        original = Mock()
        original.call.return_value = refused()
        with self.assertRaisesRegex(ValueError, "rate limit"):
            self.replay(original, [lookup("A")])
        self.assertEqual(sum(c.args[0] for c in wait.call_args_list), 61)
        self.assertEqual(original.call.call_count, 7)

    @patch("time.sleep")
    def test_a_nonretryable_refusal_stops_without_backoff(self, wait):
        original = Mock()
        original.call.return_value = refused(retryable=False)
        with self.assertRaisesRegex(ValueError, "Replay recall failed"):
            self.replay(original, [lookup("A")])
        wait.assert_not_called()
        original.call.assert_called_once()

    @patch("time.sleep")
    def test_other_retryable_failures_stop_without_backoff(self, wait):
        original = Mock()
        original.call.return_value = refused(code="another_error")
        with self.assertRaisesRegex(ValueError, "Replay recall failed"):
            self.replay(original, [lookup("A")])
        wait.assert_not_called()
        original.call.assert_called_once()

    @patch("time.sleep")
    def test_a_retry_must_still_match_the_recorded_clocks(self, wait):
        original = Mock()
        original.call.side_effect = [refused(), page("A", known_at=WHEN["valid_at"])]
        with self.assertRaisesRegex(ValueError, "clock drift"):
            self.replay(original, [lookup("A")])
        wait.assert_called_once_with(1)

    @patch("time.sleep")
    def test_limit_budget_is_shared_by_the_opening_and_its_continuation(self, wait):
        original = Mock()
        original.call.side_effect = [
            refused(),
            refused(),
            refused(),
            page("A", cursor="p"),
            refused(),
            refused(),
            refused(),
            refused(),
            page("B"),
        ]
        with self.assertRaisesRegex(ValueError, "rate limit"):
            self.replay(original, [lookup("A", include_partial=True, more=True)])
        self.assertEqual(wait.call_count, 6)

    def test_counts_previews_separately_from_primary_hits_in_each_arm(self):
        original, candidate = Mock(), Mock()
        search = lookup("A", more=True, include_partial=True)
        search["result"]["other_matches"] = [source("B")]
        original.call.side_effect = [
            page("A", cursor="p", other_matches=[source("B")]),
            page("B"),
        ]
        candidate.call.return_value = page("B", cursor="c", other_matches=[source("C")])
        counts = self.replay(original, [search], candidate)
        self.assertEqual(counts["facts_first_page"], 0)
        self.assertEqual(counts["facts_first_page_with_previews"], 1)
        self.assertEqual(counts["facts_after_pages"], 1)
        self.assertEqual(counts["candidate_facts_first_page"], 1)
        self.assertEqual(counts["candidate_facts_first_page_with_previews"], 2)

    def test_preview_and_primary_source_for_the_same_fact_count_once(self):
        original = Mock()
        search = lookup("A", more=True, include_partial=True)
        search["result"]["other_matches"] = [source("B")]
        original.call.side_effect = [
            page("A", cursor="p", other_matches=[source("B")]),
            page("B"),
        ]
        counts = replay_queries(
            original, None, [search], {"A": "1", "B": "2"}, [{"1", "2"}], texts=TEXTS
        )
        self.assertEqual(counts["facts_first_page_with_previews"], 1)

    def test_replays_hints_with_original_clocks_and_no_strict_expansion(self):
        original = Mock()
        original.call.side_effect = [page("A", cursor="new"), page("B")]
        search = {
            "tool": "recall",
            "args": {"hints": "mill access", "snapshot": "prior"},
            "result": page("A", cursor="old")["structuredContent"],
        }
        counts = self.replay(original, [search])
        self.assertEqual(
            original.call.call_args_list,
            [
                call("recall", {"hints": "mill access", **WHEN}),
                call("recall", {"cursor": "new"}),
            ],
        )
        self.assertEqual(counts["replayed_queries"], 1)
        self.assertEqual(counts["facts_after_pages"], 1)
        self.assertEqual(counts["expansion_pages"], 0)

    def test_mixed_discovery_keeps_required_terms_in_each_partition(self):
        from datetime import date

        original, candidate = Mock(), Mock()
        original.call.return_value = page("A")
        candidate.call.side_effect = [
            page("A", limitations=["selection_limit"]),
            page(
                "B",
                window={
                    "axis": "observation",
                    "from": "2025-01-01T00:00:00Z",
                    "before": "2025-01-02T00:00:00Z",
                },
            ),
            page(
                "A",
                window={
                    "axis": "observation",
                    "from": "2025-01-02T00:00:00Z",
                    "before": "2025-01-03T00:00:00Z",
                },
            ),
        ]
        selector = {"query": "mill 4", "hints": "gate access"}
        counts = replay_queries(
            original,
            candidate,
            [lookup("A", **selector)],
            {"A": "1", "B": "2"},
            [{"2"}],
            texts=TEXTS,
            candidate_stages=True,
            observation_days=(date(2025, 1, 1), date(2025, 1, 3)),
        )
        original.call.assert_called_once_with("recall", {**selector, **WHEN})
        self.assertEqual(candidate.call.call_count, 3)
        self.assertEqual(
            candidate.call.call_args_list[1],
            call(
                "recall",
                {
                    **selector,
                    "detail": "overview",
                    "snapshot": "local",
                    "window": {
                        "axis": "observation",
                        "from": "2025-01-01",
                        "before": "2025-01-02",
                    },
                },
            ),
        )
        self.assertEqual(counts["candidate_facts_after_windows"], 1)
        self.assertEqual(counts["candidate_facts_topic_only"], 0)

    def test_replay_rejects_a_changed_supplementary_preview(self):
        original = Mock()
        original.call.return_value = page("A", other_matches=[source("C")])
        search = lookup("A", include_partial=True)
        search["result"]["other_matches"] = [source("B")]
        with self.assertRaisesRegex(ValueError, "first page"):
            self.replay(original, [search])

    def replay(self, original, calls, candidate=None):
        return replay_queries(
            original,
            candidate,
            calls,
            {"A": "1", "B": "2", "C": "3"},
            [{"2"}, {"3"}],
            texts=TEXTS,
        )

    def test_window_probe_follows_cursors_and_reuses_the_candidate_snapshot(self):
        from datetime import date

        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        first_day = {
            "axis": "observation",
            "from": "2025-01-01T00:00:00Z",
            "before": "2025-01-02T00:00:00Z",
        }
        candidate.call.side_effect = [
            page("A", limitations=["selection_limit"]),
            page("B", cursor="more", window=first_day),
            page("C", window=first_day),
            page(
                "A",
                window={
                    "axis": "observation",
                    "from": "2025-01-02T00:00:00Z",
                    "before": "2025-01-03T00:00:00Z",
                },
            ),
        ]
        counts = replay_queries(
            original,
            candidate,
            [lookup(query="mill", include_partial=True)],
            {"A": "1", "B": "2", "C": "3"},
            [{"2"}, {"3"}],
            texts=TEXTS,
            candidate_stages=True,
            observation_days=(date(2025, 1, 1), date(2025, 1, 3)),
        )
        self.assertEqual(counts["candidate_facts_after_expansion"], 0)
        self.assertEqual(counts["candidate_facts_after_windows"], 2)
        self.assertEqual(
            candidate.call.call_args_list[1],
            call(
                "recall",
                {
                    "query": "mill",
                    "include_partial": True,
                    "detail": "overview",
                    "snapshot": "local",
                    "window": {
                        "axis": "observation",
                        "from": "2025-01-01",
                        "before": "2025-01-02",
                    },
                },
            ),
        )

    def test_partition_cannot_silently_change_the_applied_window(self):
        from datetime import date

        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        candidate.call.side_effect = [
            page("A", limitations=["selection_limit"]),
            page("A", window={"axis": "event"}),
            page("B"),
        ]
        with self.assertRaisesRegex(ValueError, "applied window"):
            replay_queries(
                original,
                candidate,
                [lookup(query="mill", include_partial=True)],
                {"A": "1", "B": "2"},
                [{"1"}, {"2"}],
                texts=TEXTS,
                candidate_stages=True,
                observation_days=(date(2025, 1, 1), date(2025, 1, 3)),
            )

    def test_candidate_stages_keep_filters_and_only_join_labels_after_search(self):
        original, candidate = Mock(), Mock()
        window = {"axis": "observation", "from": "2025-01-01T00:00:00Z"}
        original.call.return_value = page(window=window)
        candidate.call.side_effect = [
            page("A", cursor="next", window=window),
            page("B", window=window),
            page("A", "B", "C", window=window),
            page(window=window),
            page("D", window=window),
        ]
        query = "mill turbine service 22"
        counts = replay_queries(
            original,
            candidate,
            [lookup(query=query, window=window)],
            {"A": "1", "B": "2", "C": "3", "D": "4"},
            [{"2"}, {"3"}, {"4"}, {"5"}],
            texts=TEXTS,
            candidate_stages=True,
        )
        self.assertEqual(
            candidate.call.call_args_list,
            [
                call("recall", dict(WHEN, query=query, window=window)),
                call("recall", {"cursor": "next"}),
                call(
                    "recall",
                    {
                        "query": query,
                        "window": window,
                        "snapshot": "local",
                        "include_partial": True,
                        "detail": "overview",
                    },
                ),
                call(
                    "recall",
                    {
                        "query": "mill 22",
                        "window": window,
                        "snapshot": "local",
                        "detail": "overview",
                    },
                ),
                call(
                    "recall",
                    {
                        "query": "mill",
                        "window": window,
                        "snapshot": "local",
                        "detail": "overview",
                    },
                ),
            ],
        )
        self.assertEqual(counts["candidate_facts_first_page"], 0)
        self.assertEqual(counts["candidate_facts_after_pages"], 1)
        self.assertEqual(counts["candidate_facts_after_expansion"], 2)
        self.assertEqual(counts["candidate_facts_topic_only"], 1)
        self.assertEqual(counts["candidate_facts_unstored"], 1)

    def test_compound_subject_is_kept_whole_in_the_diagnostic_probe(self):
        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        candidate.call.side_effect = [page(), page("B"), page("A")]
        counts = replay_queries(
            original,
            candidate,
            [lookup(query="Mill-North inspection AB-17")],
            {"A": "1", "B": "2"},
            [{"1"}, {"2"}],
            texts=TEXTS,
            candidate_stages=True,
        )
        self.assertEqual(counts["candidate_facts_topic_literals"], 1)
        self.assertEqual(counts["candidate_facts_topic_only"], 1)
        self.assertEqual(
            candidate.call.call_args_list[-1],
            call(
                "recall",
                {
                    "query": "Mill-North",
                    "snapshot": "local",
                    "detail": "overview",
                },
            ),
        )

    def test_refinement_pins_the_effective_axis_without_response_metadata(self):
        original, candidate = Mock(), Mock()
        applied = {
            "axis": "observation",
            "from": "2025-01-01T00:00:00Z",
            "inferred": True,
        }
        args = {"query": "mill inspection", "window": {"from": "2025-01-01"}}
        recorded = lookup("A", **args)
        recorded["result"]["window"] = applied
        original.call.return_value = page("A", window=applied)
        candidate.call.return_value = page("A", window=applied)
        replay_queries(
            original,
            candidate,
            [recorded],
            {"A": "1"},
            [{"1"}],
            texts=TEXTS,
            candidate_stages=True,
        )
        self.assertEqual(
            candidate.call.call_args_list[-1].args[1]["window"],
            {"axis": "observation", "from": "2025-01-01T00:00:00Z"},
        )

    def test_literal_probe_keeps_signed_values_and_codes_intact(self):
        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        candidate.call.side_effect = [page(), page("A"), page("B")]
        counts = replay_queries(
            original,
            candidate,
            [lookup(query="mill A-7 speed -2.5")],
            {"A": "1", "B": "2"},
            [{"1"}, {"2"}],
            texts=TEXTS,
            candidate_stages=True,
        )
        self.assertIn(
            call(
                "recall",
                {"query": "mill A-7 -2.5", "snapshot": "local", "detail": "overview"},
            ),
            candidate.call.call_args_list,
        )
        self.assertEqual(counts["candidate_facts_topic_literals"], 1)

    def test_detail_override_only_changes_candidate_opening(self):
        original, candidate = Mock(), Mock()
        original.call.return_value = page("A")
        candidate.call.return_value = page("A", "B", cursor="more")
        counts = replay_queries(
            original,
            candidate,
            [lookup("A", detail="full", include_partial=True)],
            {"A": "1", "B": "2"},
            [{"2"}],
            texts=TEXTS,
            candidate_detail="overview",
        )
        original.call.assert_called_once_with(
            "recall", dict(WHEN, query="mill", detail="full", include_partial=True)
        )
        candidate.call.assert_called_once_with(
            "recall", dict(WHEN, query="mill", detail="overview", include_partial=True)
        )
        self.assertEqual(counts["candidate_facts_first_page"], 1)

    def test_keeps_both_clocks_and_window_but_uses_fresh_cursor_and_snapshot(self):
        original = Mock()
        window = {"axis": "observation", "from": "2025-01-01T00:00:00Z"}
        original.call.side_effect = [
            page("A", cursor="next", window=window),
            page("B", window=window),
            page("A", "B", "C", window=window),
        ]
        counts = self.replay(original, [lookup("A", more=True, window=window)])
        self.assertEqual(
            original.call.call_args_list,
            [
                call("recall", dict(WHEN, query="mill", window=window)),
                call("recall", {"cursor": "next"}),
                call(
                    "recall",
                    {
                        "query": "mill",
                        "window": window,
                        "snapshot": "local",
                        "include_partial": True,
                    },
                ),
            ],
        )
        self.assertEqual(counts["facts_first_page"], 0)
        self.assertEqual(counts["facts_after_pages"], 1)
        self.assertEqual(counts["facts_after_expansion"], 2)

    def test_compares_the_same_query_without_any_judge_or_source_ids(self):
        original = Mock()
        original.call.return_value = page()
        candidate = Mock()
        candidate.call.return_value = page("B")
        counts = self.replay(original, [lookup()], candidate)
        candidate.call.assert_called_once_with("recall", dict(WHEN, query="mill"))
        original.call.assert_called_once()
        self.assertEqual(counts["new_nonempty"], 1)
        self.assertEqual(counts["candidate_facts_first_page"], 1)

    def test_catches_dropped_source_even_when_total_does_not_change(self):
        original = Mock()
        original.call.return_value = page("B")
        candidate = Mock()
        candidate.call.return_value = page("C")
        counts = self.replay(original, [lookup("B", include_partial=True)], candidate)
        self.assertEqual(counts["query_fact_losses"], 1)
        self.assertEqual(counts["query_fact_gains"], 1)
        self.assertEqual(counts["prefix_losses"], 1)

    def test_contextual_reads_are_never_replayed_as_new_queries(self):
        original = Mock()
        counts = self.replay(
            original,
            [
                {
                    "tool": "recall",
                    "args": {"cursor": "x"},
                    "result": page("A")["structuredContent"],
                },
                {
                    "tool": "recall",
                    "args": {"ids": ["A"]},
                    "result": page("A")["structuredContent"],
                },
                {
                    "tool": "recall",
                    "args": {"query": "test"},
                    "result": {"isError": True},
                },
                {"tool": "calendar", "args": {}, "result": {}},
            ],
        )
        self.assertEqual(counts["replayed_queries"], 0)
        original.call.assert_not_called()

    def test_rejects_a_changed_first_page_before_using_a_candidate(self):
        original = Mock()
        original.call.return_value = page("C")
        candidate = Mock()
        with self.assertRaisesRegex(ValueError, "first page"):
            self.replay(original, [lookup("A")], candidate)
        candidate.call.assert_not_called()

    def test_rejects_a_changed_recording_time(self):
        original = Mock()
        original.call.return_value = page("A", known_at=WHEN["valid_at"])
        with self.assertRaisesRegex(ValueError, "clock"):
            self.replay(original, [lookup("A")])

    def test_candidate_cannot_claim_an_id_while_returning_another_source(self):
        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        candidate.call.return_value = page(items=[{"id": "B", "content": TEXTS["1"]}])
        with self.assertRaisesRegex(ValueError, "source"):
            self.replay(original, [lookup()], candidate)

    def test_candidate_preview_requires_a_verified_scalar_offset(self):
        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        preview = {"id": "B", "content": "озеро", "preview_offset": 5}
        candidate.call.return_value = page("A", other_matches=[preview])
        with self.assertRaisesRegex(ValueError, "source"):
            self.replay(original, [lookup()], candidate)

    def test_candidate_preview_accepts_a_verified_nonprefix_excerpt(self):
        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        preview = {"id": "B", "content": "озеро", "preview_offset": 6}
        candidate.call.return_value = page("A", other_matches=[preview])
        counts = self.replay(original, [lookup()], candidate)
        self.assertEqual(counts["candidate_facts_first_page"], 0)
        self.assertEqual(counts["candidate_facts_first_page_with_previews"], 1)

    def test_original_continuation_cannot_move_a_fragment_inside_its_source(self):
        original = Mock()
        original.call.side_effect = [
            page("A", cursor="more"),
            page(items=[{"id": "B", "content": "озеро"}], source_offset=1),
        ]
        with self.assertRaisesRegex(ValueError, "source"):
            self.replay(original, [lookup("A", more=True, include_partial=True)])

    def test_unavailable_item_in_a_query_cannot_earn_credit(self):
        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        candidate.call.return_value = page(items=[{"id": "B", "status": "unavailable"}])
        with self.assertRaisesRegex(ValueError, "source"):
            self.replay(original, [lookup()], candidate)

    def test_candidate_must_use_the_frozen_id_mapping(self):
        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        candidate.call.return_value = page("D")
        with self.assertRaisesRegex(ValueError, "source"):
            self.replay(original, [lookup()], candidate)

    def test_candidate_cannot_move_a_cutoff_by_one_nanosecond(self):
        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        candidate.call.return_value = page(
            "B", known_at="2026-02-02T00:00:00.000000001Z"
        )
        with self.assertRaisesRegex(ValueError, "clock"):
            self.replay(original, [lookup()], candidate)

    def test_opening_requires_a_usable_local_snapshot(self):
        original = Mock()
        original.call.return_value = page(snapshot="")
        with self.assertRaisesRegex(ValueError, "snapshot"):
            self.replay(original, [lookup()])

    def test_empty_cursor_cannot_look_like_a_complete_selection(self):
        original = Mock()
        original.call.return_value = page(cursor="")
        with self.assertRaisesRegex(ValueError, "cursor"):
            self.replay(original, [lookup()])

    def test_opening_cannot_omit_a_requested_window_even_if_the_recording_did(self):
        original = Mock()
        original.call.return_value = page()
        search = lookup(window={"axis": "observation", "from": WHEN["valid_at"]})
        del search["result"]["window"]
        with self.assertRaisesRegex(ValueError, "window"):
            self.replay(original, [search])

    def test_rejects_a_cursor_that_switches_snapshots_at_the_same_clocks(self):
        original = Mock()
        original.call.side_effect = [
            page("A", cursor="next"),
            page("B", snapshot="other"),
        ]
        with self.assertRaisesRegex(ValueError, "snapshot"):
            self.replay(original, [lookup("A", more=True, include_partial=True)])

    def test_rejects_a_cursor_that_changes_the_window(self):
        original = Mock()
        original.call.side_effect = [
            page("A", cursor="next"),
            page("B", window={"axis": "event", "before": WHEN["valid_at"]}),
        ]
        with self.assertRaisesRegex(ValueError, "window"):
            self.replay(original, [lookup("A", more=True, include_partial=True)])

    def test_expansion_must_keep_its_requested_snapshot(self):
        original = Mock()
        original.call.side_effect = [page("A"), page("A", "B", snapshot="other")]
        with self.assertRaisesRegex(ValueError, "snapshot"):
            self.replay(original, [lookup("A")])

    def test_expansion_must_preserve_an_inferred_window(self):
        original = Mock()
        request = lookup("A", window={"before": WHEN["valid_at"]})
        applied = {"axis": "event", "before": WHEN["valid_at"], "inferred": True}
        request["result"]["window"] = applied
        original.call.side_effect = [page("A", window=applied), page("A", "B")]
        with self.assertRaisesRegex(ValueError, "window"):
            self.replay(original, [request])

    def test_rejects_repeated_cursor_instead_of_counting_incomplete_read(self):
        original = Mock()
        original.call.return_value = page("A", cursor="next")
        with self.assertRaisesRegex(ValueError, "cursor"):
            self.replay(original, [lookup("A", more=True)])

    def test_supplement_cannot_silently_displace_a_strict_source(self):
        original = Mock()
        original.call.side_effect = [page("A"), page("B")]
        with self.assertRaisesRegex(ValueError, "prefix"):
            self.replay(original, [lookup("A")])

    def test_partition_budget_also_bounds_cursor_reads(self):
        from datetime import date

        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        window = {
            "axis": "observation",
            "from": "2025-01-01T00:00:00Z",
            "before": "2025-01-02T00:00:00Z",
        }
        candidate.call.side_effect = [
            page("A", limitations=["selection_limit"]),
            *(page("A", window=window, cursor=str(i)) for i in range(256)),
            page("B", window=window),
        ]
        with self.assertRaisesRegex(ValueError, "budget"):
            replay_queries(
                original,
                candidate,
                [lookup(query="mill", include_partial=True)],
                {"A": "1"},
                [{"1"}],
                texts=TEXTS,
                candidate_stages=True,
                observation_days=(date(2025, 1, 1), date(2025, 1, 3)),
            )
        self.assertEqual(candidate.call.call_count, 257)

    def test_explicit_window_budget_can_complete_a_large_diagnostic(self):
        from datetime import date

        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        left = {
            "axis": "observation",
            "from": "2025-01-01T00:00:00Z",
            "before": "2025-01-02T00:00:00Z",
        }
        right = {**left, "from": left["before"], "before": "2025-01-03T00:00:00Z"}
        candidate.call.side_effect = [
            page("A", limitations=["selection_limit"]),
            *(page("A", window=left, cursor=str(i)) for i in range(255)),
            page("A", window=left),
            page("B", window=right),
        ]
        counts = replay_queries(
            original,
            candidate,
            [lookup(query="mill", include_partial=True)],
            {"A": "1", "B": "2"},
            [{"1"}, {"2"}],
            texts=TEXTS,
            candidate_stages=True,
            observation_days=(date(2025, 1, 1), date(2025, 1, 3)),
            window_page_budget=257,
        )
        self.assertEqual(counts["candidate_window_pages"], 257)
        self.assertEqual(counts["candidate_facts_after_windows"], 2)
        self.assertEqual(counts["candidate_facts_after_pages"], 1)
        self.assertEqual(counts["candidate_window_page_budget"], 257)

    def test_custom_window_budget_stops_before_requesting_a_second_partition(self):
        from datetime import date

        original, candidate = Mock(), Mock()
        original.call.return_value = page()
        candidate.call.side_effect = [
            page("A", limitations=["selection_limit"]),
            page(
                "A",
                window={
                    "axis": "observation",
                    "from": "2025-01-01T00:00:00Z",
                    "before": "2025-01-02T00:00:00Z",
                },
            ),
        ]
        with self.assertRaisesRegex(ValueError, "budget"):
            replay_queries(
                original,
                candidate,
                [lookup(query="mill", include_partial=True)],
                {"A": "1"},
                [{"1"}],
                texts=TEXTS,
                candidate_stages=True,
                observation_days=(date(2025, 1, 1), date(2025, 1, 3)),
                window_page_budget=1,
            )
        self.assertEqual(candidate.call.call_count, 2)

    def test_expansion_preserves_an_unapplied_range_and_skips_topic_probes(self):
        params = {"from": "2026-01-01", "before": "2026-02-01"}
        search = lookup("A", query="mill maintenance", window=params)
        del search["result"]["window"]
        search["result"]["limitations"] = ["ambiguous_axis"]
        original, candidate = Mock(), Mock()
        original.call.return_value = page("A", limitations=["ambiguous_axis"])
        candidate.call.return_value = page("A", limitations=["ambiguous_axis"])
        stats = replay_queries(
            original,
            candidate,
            [search],
            {"A": "1"},
            [{"1"}],
            texts=TEXTS,
            candidate_stages=True,
        )
        self.assertEqual(stats["changed_first_pages"], 0)
        self.assertEqual(candidate.call.call_count, 2)
        self.assertEqual(candidate.call.call_args.args[1]["window"], params)

    def test_ambiguity_cannot_cover_up_a_dropped_explicit_axis(self):
        original = Mock()
        original.call.return_value = page("A", limitations=["ambiguous_axis"])
        search = lookup("A", window={"axis": "observation", "from": "2026-01-01"})
        del search["result"]["window"]
        search["result"]["limitations"] = ["ambiguous_axis"]
        with self.assertRaisesRegex(ValueError, "window"):
            self.replay(original, [search])

    def test_a_replay_cannot_report_both_an_applied_and_an_ambiguous_window(self):
        original = Mock()
        actual = {"axis": "event", "from": WHEN["valid_at"], "inferred": True}
        original.call.return_value = page(
            "A", window=actual, limitations=["ambiguous_axis"]
        )
        search = lookup("A", window={"from": WHEN["valid_at"]})
        search["result"].update(window=actual, limitations=["ambiguous_axis"])
        with self.assertRaisesRegex(ValueError, "window"):
            self.replay(original, [search])

    def test_an_unacknowledged_missing_implicit_window_remains_an_error(self):
        original = Mock()
        original.call.return_value = page("A")
        search = lookup("A", window={"from": WHEN["valid_at"]})
        del search["result"]["window"]
        with self.assertRaisesRegex(ValueError, "window"):
            self.replay(original, [search])
