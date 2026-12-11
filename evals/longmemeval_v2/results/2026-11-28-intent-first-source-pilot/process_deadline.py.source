"""POSIX outer watchdog for native local eval coordinators.

Place validation, model startup, capture and cleanup inside the command. Its
owned descendants must inherit the group (no setsid/start_new_session); a
self-detaching or external runtime is outside this adapter's contract. Windows
contributors can run the deterministic evals without this native POSIX adapter.
"""
import argparse
import json
import math
import os
import signal
from pathlib import Path
import subprocess
import time


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--seconds', type=float, required=True)
    parser.add_argument('--receipt', type=Path, required=True)
    parser.add_argument('command', nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ['--'] else args.command
    if os.name != 'posix':
        parser.error('this native process-group adapter requires POSIX')
    if not math.isfinite(args.seconds) or args.seconds <= 0 or not command:
        parser.error('a finite positive deadline and command are required')
    # Claim exclusively before starting work: a capture receipt is never replaced.
    with args.receipt.open('x') as receipt:
        started = time.monotonic()
        child, timed_out, error = None, False, None
        try:
            child = subprocess.Popen(command, stdin=subprocess.DEVNULL, start_new_session=True)
            try:
                child.wait(timeout=max(0, args.seconds-(time.monotonic()-started)))
            except subprocess.TimeoutExpired:
                timed_out = True
                # Cleanup is shared with normal exit: a coordinator can exit
                # while its owned runtime still holds inherited resources.
        except OSError as failure:
            error = type(failure).__name__
        finally:
            if child is not None:
                try:
                    os.killpg(child.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass
                child.wait(timeout=5)
            json.dump({'schema':'native-process-deadline/v1',
                       'deadline_seconds':args.seconds,
                       'elapsed_seconds':time.monotonic()-started,
                       'timed_out':timed_out,'error_type':error,
                       'child_returncode':None if child is None else child.returncode,
                       'cleanup_scope':'owned inherited POSIX process group; detached/external processes excluded',
                       'cleanup_grace_seconds':5}, receipt, indent=2)
            receipt.write('\n')
        return 124 if timed_out else (1 if error else child.returncode)


if __name__ == '__main__':
    raise SystemExit(main())
