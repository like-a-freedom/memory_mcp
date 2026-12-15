"""One-to-one history materialization and addressed readback contracts."""

import unittest
from unittest.mock import Mock, call

from raw_history import materialize, verify_contents

WHEN = "2028-04-04T18:00:00+02:00"
SESSION = {"id": "test", "messages": ["Crème brûlée"], "narrative_date": WHEN}


def page(text, **extra):
    item = {"id": "a", "content": text, "observed_at": "2028-04-04T16:00:00Z"}
    return {"structuredContent": {"valid_at": WHEN, "items": [item], **extra}}


class RawHistory(unittest.TestCase):
    def test_only_the_original_statement_and_date_are_ingested(self):
        item = materialize({**SESSION, "mock_state": {"label": "hidden"}})
        self.assertEqual(
            item,
            {
                "content": "Crème brûlée",
                "observed_at": WHEN,
                "origin": "user_statement",
            },
        )

    def test_multiple_messages_cannot_be_silently_dropped(self):
        with self.assertRaises(ValueError):
            materialize({**SESSION, "messages": ["one", "two"]})

    def test_readback_respects_observation_time_and_follows_cursor_alone(self):
        server = Mock()
        server.call.side_effect = [page("Crème ", cursor="next"), page("brûlée")]
        verify_contents(server, [SESSION], {"a": "test"})
        self.assertEqual(
            server.call.call_args_list,
            [
                call("recall", {"ids": ["a"], "valid_at": WHEN, "detail": "full"}),
                call("recall", {"cursor": "next"}),
            ],
        )

    def test_trailing_whitespace_is_part_of_the_source(self):
        server = Mock()
        server.call.return_value = page("Crème brûlée\n")
        verify_contents(
            server, [{**SESSION, "messages": ["Crème brûlée\n"]}], {"a": "test"}
        )

    def test_empty_response_cannot_certify_a_store(self):
        server = Mock()
        server.call.return_value = {
            "structuredContent": {"valid_at": WHEN, "items": []}
        }
        with self.assertRaisesRegex(ValueError, "content"):
            verify_contents(server, [SESSION], {"a": "test"})

    def test_truncated_text_is_detected(self):
        server = Mock()
        server.call.return_value = page("Crème")
        with self.assertRaisesRegex(ValueError, "content"):
            verify_contents(server, [SESSION], {"a": "test"})

    def test_repeated_cursor_does_not_loop(self):
        server = Mock()
        server.call.return_value = page("C", cursor="next")
        with self.assertRaisesRegex(ValueError, "cursor"):
            verify_contents(server, [SESSION], {"a": "test"})
