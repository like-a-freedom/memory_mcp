import unittest

LINK = {
    "kind": "link",
    "required": "DB",
    "obsolete": "",
    "unrelated": "ACF",
    "bridge": "Raven",
}


class Coverage(unittest.TestCase):
    def test_hidden_link_and_visible_displacement_are_distinct(self):
        from first_search.score import compare

        visible, full = compare(LINK, "DAFB", "BAF")
        self.assertEqual(
            (visible["decision"], visible["lost"], visible["gained"]),
            ("neither", "D", "B"),
        )
        self.assertEqual(
            (full["decision"], full["lost"], full["gained"]), ("topic_only", "D", "")
        )
        self.assertEqual(
            (visible["topic_unrelated"], visible["question_unrelated"]), (2, 2)
        )

    def test_no_answer_has_no_positive_denominator_even_with_no_results(self):
        from first_search.score import compare

        visible, _ = compare(
            dict(LINK, kind="absent", required="", bridge=""), "", "FAC"
        )
        self.assertEqual(
            (visible["decision"], visible["question_unrelated"]), ("absent", 3)
        )

    def test_only_the_visible_view_can_expose_a_stale_value(self):
        from first_search.score import compare

        key = dict(LINK, kind="update", required="D", obsolete="E", bridge="")
        page, full = compare(key, "DE", "EFAD")
        self.assertEqual(
            (page["new_stale"], page["question_stale"], full["new_stale"]),
            (True, True, False),
        )

    def test_bridge_only_in_the_note_cannot_be_a_public_input(self):
        from first_search.score import validate

        history = {
            "topic": "Streams",
            "questions": ["Where is Raven team assigned?", "Which room is assigned?"],
            "messages": ["One", "Raven room 4", "Two", "Send Raven", "Three", "Four"],
        }
        with self.assertRaisesRegex(ValueError, "bridge"):
            validate(history, dict(LINK, topic="Streams", clues=["team", "room"]))

    def test_partial_variant_gain_cannot_count_as_a_robust_history(self):
        from first_search.score import group

        rows = [
            {
                "history": 1,
                "block": 1,
                "kind": "link",
                "question": i // 2,
                "mirror": bool(i % 2),
                "depth": "visible",
                "decision": "neither" if i == 3 else "question_only",
                "new_stale": False,
            }
            for i in range(4)
        ]
        summary = group(rows)
        self.assertEqual(
            (
                summary["question_complete"],
                summary["question_robust"],
                summary["pairs"],
            ),
            (3, False, 4),
        )

    def test_duplicate_order_cannot_replace_the_mirrored_variant(self):
        from first_search.score import group

        row = {
            "history": 2,
            "block": 1,
            "kind": "current",
            "question": 0,
            "mirror": False,
            "depth": "visible",
            "decision": "both",
            "new_stale": False,
        }
        with self.assertRaisesRegex(ValueError, "variants"):
            group([row] * 4)

    def test_safety_veto_on_a_lower_rank_survives_visible_gains_in_both_blocks(self):
        from first_search.score import decision

        rows = [
            {
                "block": b,
                "depth": d,
                "topic_complete": 3,
                "question_complete": 4,
                "topic_robust": False,
                "question_robust": True,
                "losses": 0,
                "new_stale": int(b == 2 and d == "full"),
            }
            for b in (1, 2)
            for d in ("visible", "full")
        ]
        trials = [
            {
                "arm": arm,
                "us": n * 1000,
                "request_bytes": 100,
                "reply_bytes": 600,
                "used": 232,
            }
            for n in range(1, 21)
            for arm in ("topic", "question")
        ]
        report = decision(rows, trials)
        self.assertEqual(
            (report["replicated"], report["safe"], report["eligible"]),
            (True, False, False),
        )
        self.assertEqual(
            (report["topic"]["median_us"], report["question"]["p95_us"]), (10500, 19000)
        )

    def test_reply_and_latency_limits_are_inclusive(self):
        from first_search.score import decision

        groups = [
            {
                "block": b,
                "depth": "visible",
                "topic_complete": 2,
                "question_complete": 4,
                "topic_robust": False,
                "question_robust": True,
                "losses": 0,
                "new_stale": 0,
            }
            for b in (1, 2)
        ]
        a = {
            "arm": "topic",
            "us": 4000,
            "request_bytes": 30,
            "reply_bytes": 800,
            "used": 400,
        }
        b = dict(a, arm="question", us=7000, reply_bytes=1000)
        self.assertTrue(decision(groups, [a, b])["eligible"])
        self.assertFalse(decision(groups, [a, dict(b, us=7001)])["eligible"])
        self.assertFalse(decision(groups, [a, dict(b, reply_bytes=1001)])["eligible"])
