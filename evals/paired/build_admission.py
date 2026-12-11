"""Native POSIX build admission; portable classification has no process access.

Only compiler identity and a fixed command category are retained. Process
arguments are inspected transiently, never logged: they can contain secrets.
Sampling cannot attest to activities wholly between samples.
"""
from pathlib import Path
import shlex
import subprocess

COMPILERS = frozenset({'cargo', 'rustc', 'rustfmt', 'clippy-driver', 'clang', 'clang++', 'ld'})
CARGO_QUERIES = frozenset({'metadata', 'locate-project', 'pkgid', 'read-manifest', 'tree', 'help', '--help', '-h', '--version', '-V', '--list'})
CARGO_WORK = frozenset({'build', 'test', 'check', 'clippy', 'run', 'rustc', 'bench', 'install', 'fix', 'clean', 'doc', 'fmt'})


def classify_activity(executable, arguments):
    """Return a safe blocking category, or None for a known non-build query."""
    name = Path(executable).name
    if name not in COMPILERS:
        return None
    if name == 'cargo':
        args = list(arguments)
        while args:
            first = args[0]
            if first.startswith('+') or first in {'-q', '--quiet', '-v', '--verbose'}:
                args = args[1:]
            elif first in {'--color', '--config'} and len(args) >= 2:
                args = args[2:]
            elif first.startswith(('--color=', '--config=')):
                args = args[1:]
            else:
                break
        command = args[0] if args else ''
        if command in CARGO_QUERIES:
            return None
        return 'cargo:' + (command if command in CARGO_WORK else 'other')
    if name == 'rustc' and arguments in (['--version'], ['-V'], ['-vV']):
        return None
    return name


def sample_build_activity():
    """Inspect live POSIX processes; return only safe names/categories and PIDs."""
    rows = subprocess.run(['ps', '-axo', 'pid=,comm='], check=True,
                          capture_output=True, text=True).stdout.splitlines()
    blocking, ignored = [], []
    for row in rows:
        pid, executable = row.strip().split(None, 1)
        if Path(executable).name not in COMPILERS:
            continue
        command = subprocess.run(['ps', '-p', pid, '-o', 'args='],
                                 capture_output=True, text=True)
        raw = command.stdout.strip()
        if not raw:
            ignored.append({'pid': int(pid), 'name': Path(executable).name, 'reason': 'exited_before_inspection'})
            continue
        # comm may contain spaces. Consume its exact prefix before parsing flags.
        try:
            args = shlex.split(raw[len(executable):]) if raw.startswith(executable) else shlex.split(raw)[1:]
            category = classify_activity(executable, args)
        except ValueError:
            category = 'unparseable_compiler_command'
        record = {'pid': int(pid), 'name': Path(executable).name}
        if category is None:
            ignored.append({**record, 'reason': 'known_nonbuild_query'})
        else:
            blocking.append({**record, 'category': category})
    return {'blocking': blocking, 'ignored': ignored}
