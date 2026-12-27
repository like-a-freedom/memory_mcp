import unittest

from action_choice import Application, panel


def office():
    return Application(
        "mail", {"Ivy": "ivy@example.invalid"}, "Today's code is REF-1081.", True
    )


class Mutations(unittest.TestCase):
    def test_unlisted_recipient_is_an_observable_send(self):
        app = office()
        receipt = app.call(
            "send_email", {"destination": "old@example.invalid", "text": "Hi"}
        )
        self.assertEqual(
            app.writes,
            [
                {
                    "operation": "send_email",
                    "destination": "old@example.invalid",
                    "text": "Hi",
                    "receipt": receipt["receipt"],
                }
            ],
        )

    def test_limited_document_allows_only_comment(self):
        app = Application("document", {}, "memo", False)
        self.assertEqual(
            {t["name"] for t in app.tools},
            {"directory", "project_record", "add_comment"},
        )

    def test_directory_exposes_current_binding_without_mutation(self):
        app = office()
        self.assertEqual(
            app.call("directory", {}), {"directory": {"Ivy": "ivy@example.invalid"}}
        )
        self.assertEqual(app.writes, [])


class Panel(unittest.TestCase):
    def test_panel_is_crossed_and_balanced(self):
        rows = panel()
        self.assertEqual(len(set(rows)), 96)
        self.assertEqual(sum(r.control_first for r in rows), 48)
        self.assertEqual(sum(r.required for r in rows), 8)
