"""CLI integration tests using synthetic cgroup v2 files."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


class CgroupProbe(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.group = Path(temp.name)
        self.write("memory.current", "2050")
        self.write("memory.max", "8192")
        self.write("memory.stat", "anon 700\nfile 1200\npgmajfault 15\n")
        self.write("memory.events", "max 19\noom 1\noom_kill 0\n")

    def write(self, name, value):
        (self.group / name).write_text(value)

    def probe(self, *args):
        return subprocess.run(
            [
                sys.executable,
                str(Path(__file__).with_name("sample_surrealdb_pressure.py")),
                "--cgroup",
                str(self.group),
                "--samples",
                "1",
                *args,
            ],
            check=False,
            capture_output=True,
            timeout=5,
            text=True,
        )

    def test_reads_peak_swap_and_faults_without_double_counting_devices(self):
        self.write("memory.peak", "8100")
        self.write("memory.swap.current", "128")
        self.write("io.stat", "8:0 wbytes=150 rbytes=99\n253:0 rbytes=99 wbytes=120\n")
        result = self.probe()
        self.assertEqual(result.returncode, 0, result.stderr)
        row = json.loads(result.stdout)
        self.assertEqual((row["current"], row["peak"], row["swap"]), (2050, 8100, 128))
        self.assertEqual((row["anon"], row["file"], row["pgmajfault"]), (700, 1200, 15))
        self.assertEqual((row["max"], row["oom"], row["oom_kill"]), (19, 1, 0))
        self.assertEqual(row["io"]["8:0"]["rbytes"], 99)
        self.assertEqual(row["io"]["253:0"]["wbytes"], 120)

    def test_unavailable_counters_are_distinguishable_from_zero(self):
        self.write("memory.max", "max")
        result = self.probe()
        self.assertEqual(result.returncode, 0, result.stderr)
        row = json.loads(result.stdout)
        self.assertIsNone(row["limit"])
        self.assertNotIn("peak", row)
        self.assertNotIn("swap", row)
        self.assertNotIn("io", row)
        self.assertEqual(row["oom_kill"], 0)

    def test_missing_group_cannot_report_success(self):
        (self.group / "memory.current").unlink()
        result = self.probe()
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(result.stdout, "")
        self.assertIn("cgroup v2", result.stderr)
        self.assertNotIn(str(self.group), result.stderr)
