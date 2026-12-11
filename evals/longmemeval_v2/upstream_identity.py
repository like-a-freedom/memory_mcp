"""Verify the upstream code selected by the pinned evaluation entry points."""

import hashlib
from pathlib import Path
import re
import subprocess
import sys


PINNED_COMMIT = re.search(
    r'^LONGMEMEVAL_V2_REPO_COMMIT="([0-9a-f]{40})"$',
    Path(__file__).with_name('pins.env').read_text(), re.MULTILINE,
).group(1)


def verify_upstream(harness):
    """Require the pinned checkout and its unmodified imported Python sources."""
    source = getattr(harness, '__file__', None)
    if source is None:
        raise ValueError('upstream harness has no source identity')
    directory = Path(source).resolve().parent

    def git(*args):
        try:
            return subprocess.check_output(
                ['git', '-C', str(directory), *args], stderr=subprocess.PIPE,
                text=True, timeout=10,
            ).strip()
        except (OSError, subprocess.SubprocessError) as error:
            raise ValueError('upstream requires an unmodified pinned git checkout') from error

    root = Path(git('rev-parse', '--show-toplevel')).resolve()
    directory = root
    revision = git('rev-parse', 'HEAD')
    if revision != PINNED_COMMIT:
        raise ValueError('upstream revision differs from pins.env')
    git('diff', '--quiet', '--no-ext-diff', '--no-textconv', PINNED_COMMIT,
        '--', 'evaluation', 'memory_modules')
    untracked = git('ls-files', '--others', '--exclude-standard', '--', 'evaluation', 'memory_modules')
    if any(Path(name).suffix == '.py' for name in untracked.splitlines()):
        raise ValueError('upstream contains untracked Python source')
    tracked = set(git('ls-tree', '-r', '--name-only', PINNED_COMMIT,
                      '--', 'evaluation', 'memory_modules').splitlines())

    sources = {}
    for name, module in tuple(sys.modules.items()):
        if name.split('.')[0] not in {'evaluation', 'memory_modules'}:
            continue
        file = getattr(module, '__file__', None)
        if file is None:
            raise ValueError(f'upstream imported module has no source identity: {name}')
        path = Path(file).resolve()
        expected = root.joinpath(*name.split('.'))
        if path not in (expected.with_suffix('.py'), expected / '__init__.py'):
            raise ValueError(f'upstream imported module is outside the pinned checkout: {name}')
        relative = str(path.relative_to(root))
        if relative not in tracked:
            raise ValueError(f'upstream imported module is absent from the pinned revision: {name}')
        sources[relative] = hashlib.sha256(path.read_bytes()).hexdigest()
    if sources.get('evaluation/harness.py') != hashlib.sha256(Path(source).read_bytes()).hexdigest():
        raise ValueError('upstream harness differs from the imported source')
    return {'commit': revision, 'source_sha256': sources}
