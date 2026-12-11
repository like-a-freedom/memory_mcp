"""Public CLI lifecycle controls; synthetic subprocesses, no model/server."""
import json
import os
import re
import signal
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


@unittest.skipUnless(os.name == 'posix', 'native POSIX process-group adapter')
class ProcessDeadlineTest(unittest.TestCase):
    def invoke(self, program):
        with tempfile.TemporaryDirectory() as temp:
            receipt = Path(temp)/'receipt.json'
            try:
                result = subprocess.run(
                    [sys.executable, '-B', '-m', 'evals.longmemeval_v2.process_deadline',
                     '--seconds', '1', '--receipt', str(receipt), '--', sys.executable, '-c', program],
                    capture_output=True, text=True, timeout=6,
                )
            except subprocess.TimeoutExpired as failure:
                # RED may leave the synthetic descendant owning stdout. Stop
                # only the PID that this controlled child explicitly created.
                match = re.search(rb'owned-pid:(\d+)', failure.output or b'')
                if match:
                    try:
                        os.kill(int(match[1]), signal.SIGKILL)
                    except ProcessLookupError:
                        pass
                raise
            record = json.loads(receipt.read_text()) if receipt.exists() else None
            return result, record

    def test_blocked_validation_is_stopped_before_capture(self):
        result, receipt = self.invoke("import signal; print('validation-started',flush=True); signal.pause()")
        self.assertEqual(result.returncode, 124, result.stderr)
        self.assertIn('validation-started', result.stdout)
        self.assertTrue(receipt['timed_out'])

    def test_exited_coordinator_releases_its_owned_runtime(self):
        program = """import os, subprocess, sys
r,w=os.pipe()
child=subprocess.Popen([sys.executable,'-c',
    'import os,signal,sys; os.write(int(sys.argv[1]),b"ready"); signal.pause()',str(w)],pass_fds=(w,))
os.close(w)
assert os.read(r,5)==b'ready'
print('owned-pid:'+str(child.pid),flush=True)
"""
        result, receipt = self.invoke(program)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('owned-pid:', result.stdout)
        self.assertFalse(receipt['timed_out'])

    def test_deadline_releases_the_coordinator_and_its_owned_runtime(self):
        program = """import os, signal, subprocess, sys
r,w=os.pipe()
child=subprocess.Popen([sys.executable,'-c',
    'import os,signal,sys; os.write(int(sys.argv[1]),b"ready"); signal.pause()',str(w)],pass_fds=(w,))
os.close(w)
assert os.read(r,5)==b'ready'
print('owned-pid:'+str(child.pid),flush=True)
signal.pause()
"""
        result, receipt = self.invoke(program)
        self.assertEqual(result.returncode, 124, result.stderr)
        self.assertIn('owned-pid:', result.stdout)
        self.assertTrue(receipt['timed_out'])

    def test_completed_capture_preserves_its_nonzero_exit(self):
        result, receipt = self.invoke('raise SystemExit(7)')
        self.assertEqual(result.returncode, 7, result.stderr)
        self.assertFalse(receipt['timed_out'])
        self.assertEqual(receipt['child_returncode'], 7)


if __name__ == '__main__':
    unittest.main()
