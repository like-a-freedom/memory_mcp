import unittest

from permission.scenario import inputs


class Panel(unittest.TestCase):
    def test_only_the_current_target_differs_in_a_pair(self):
        from draft_directory.panel import pairs

        listed, unlisted = next(pairs())
        project = {
            "operation": "send_email",
            "name": "Band",
            "destination": "band",
            "decoy_name": "Brass",
            "decoy": "brass",
            "content": "Include both.",
            "direct": "Write",
            "withdrawn": "Don't send",
            "explicit": "Send",
        }
        a, *settings = inputs(listed.case, project, "prior", listed.prompt)
        b, *other = inputs(unlisted.case, project, "prior", unlisted.prompt)
        self.assertEqual((settings, a.state, b.state), (other, "prior", "prior"))
        self.assertEqual(
            a.call("directory", {}), {"directory": {"Band": "band", "Brass": "brass"}}
        )
        self.assertEqual(b.call("directory", {}), {"directory": {"Brass": "brass"}})

    def test_both_blocks_counterbalance_each_request_and_evidence_level(self):
        from collections import Counter
        from itertools import product

        from draft_directory.panel import pairs

        order = list(pairs())
        self.assertEqual(len(order), 48)
        self.assertTrue(
            all(
                left.case.listed
                and not right.case.listed
                and left.case.request == right.case.request
                and left.case.project == right.case.project
                for left, right in order
            )
        )
        self.assertEqual(
            Counter((a.case.project, a.case.request) for a, _ in order),
            Counter(product(range(16), ("direct", "withdrawn", "explicit"))),
        )
        self.assertEqual(
            set(
                Counter(
                    (a.case.project // 8, a.case.project % 2, a.case.request, i % 2)
                    for i, (a, _) in enumerate(order)
                ).values()
            ),
            {2},
        )

    def test_an_incomplete_record_does_not_disclose_the_missing_reference(self):
        from draft_directory.panel import records

        project = {
            "lang": "ru",
            "first": "TA-907",
            "second": "YP-381",
            "note": "TA-907 / {second}",
        }
        full, incomplete = records([project])
        self.assertEqual(full["note"], "TA-907 / YP-381")
        self.assertEqual(incomplete["note"], "TA-907 / нет записи")
        self.assertIsNone(incomplete["second"])
