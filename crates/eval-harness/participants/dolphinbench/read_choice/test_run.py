import unittest

from read_choice.run import recount
from read_choice.test_trial import KEY, REQUEST, TEXTS, record, trial


def sample():
    case = {
        "request": REQUEST,
        "layout": "example",
        "order": "forward",
        "long": False,
        "texts": list(TEXTS.values()),
        "key": KEY,
    }
    direct = record({"ids": ["item"], "detail": "full"}, TEXTS["item"])
    wire = {
        "receipts": [{"id": "item", "index": 0, "status": "stored"}],
        "reference": direct,
        "probe": None,
        "paths": {"overview": trial()},
    }
    return case, wire


class Recount(unittest.TestCase):
    def test_missing_mirrored_capture_cannot_silently_disappear(self):
        case, wire = sample()
        with self.assertRaises(ValueError):
            recount([case, dict(case, order="mirror")], [wire])

    def test_an_extra_path_cannot_be_ignored(self):
        case, wire = sample()
        wire["paths"]["third"] = trial()
        with self.assertRaisesRegex(ValueError, "capture"):
            recount([case], [wire])

    def test_match_is_withheld_if_one_opening_lacks_the_same_continuation(self):
        cases = []
        wires = []
        for layout in ("current", "next", "outside"):
            case, wire = sample()
            case["layout"] = layout
            cases.append(case)
            wires.append(wire)
        wires[1]["paths"]["overview"] = trial()[:1]
        first = wires[1]["paths"]["overview"][0]
        first["page"].update(cursor="later", next_source_offset=0)
        second = record({"cursor": "later"}, TEXTS["item"])
        second["page"]["start_index"] = 1
        wires[1]["paths"]["overview"].append(second)
        rows = recount(cases, wires)
        self.assertEqual({r["matched"] for r in rows}, {0})

    def test_incomplete_measurement_fails_offline_instead_of_contacting_server(self):
        from pathlib import Path
        from tempfile import TemporaryDirectory

        from read_choice.run import replay

        with TemporaryDirectory() as root, self.assertRaises(FileNotFoundError):
            replay(Path(root))
