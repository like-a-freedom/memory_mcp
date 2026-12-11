"""Bounded completion channel owned by one evaluation process.

The child inherits the coordinator's process group so the outer watchdog also
owns its lifetime. No listener, proxy, redirect or service discovery is involved.
"""
import asyncio
import json
import math

from .inference_attempts import completion_body
from .source_references import unique_object


class OwnedCompletionProcess:
    def __init__(self, command, *, model, startup_timeout=90, stderr=None):
        self.command = command
        self.model = model
        self.startup_timeout = startup_timeout
        self.stderr = stderr
        self.process = None
        self.cleanup_error = None
        self.sequence = 0
        self.lock = asyncio.Lock()

    @property
    def returncode(self):
        return self.process.returncode if self.process else None

    async def _read(self):
        line = await self.process.stdout.readline()
        if not line:
            raise ConnectionError('completion worker closed its channel')
        value = json.loads(line, object_pairs_hook=unique_object)
        if not isinstance(value, dict):
            raise ValueError('completion worker envelope must be an object')
        return value

    async def __aenter__(self):
        if self.process is not None:
            raise ValueError('completion worker cannot be reused')
        self.process = await asyncio.create_subprocess_exec(
            *self.command, stdin=asyncio.subprocess.PIPE,
            stdout=asyncio.subprocess.PIPE, stderr=self.stderr, limit=1024 * 1024)
        try:
            async with asyncio.timeout(self.startup_timeout):
                ready = await self._read()
                if ready != {'event': 'ready', 'model': self.model}:
                    raise ValueError('completion worker startup identity mismatch')
        except BaseException:
            await self.close()
            raise
        return self

    async def complete(self, **request):
        if request.get('model') != self.model:
            raise ValueError('completion request model identity mismatch')
        timeout = request.get('timeout', 60)
        if isinstance(timeout, bool) or not isinstance(timeout, (int, float)) or not math.isfinite(timeout) or timeout <= 0:
            raise ValueError('completion timeout must be finite and positive')
        async with self.lock:
            if self.process is None or self.returncode is not None:
                raise ConnectionError('completion worker is not running')
            self.sequence += 1
            try:
                async with asyncio.timeout(min(timeout, 60)):
                    payload = {'id': self.sequence, 'request': request}
                    self.process.stdin.write((json.dumps(payload, allow_nan=False) + '\n').encode())
                    await self.process.stdin.drain()
                    reply = await self._read()
                    if type(reply.get('id')) is not int or reply['id'] != self.sequence:
                        raise ValueError('completion reply identity mismatch')
                    if set(reply) != {'id', 'response'}:
                        raise ValueError('completion reply envelope mismatch')
                    return completion_body(reply['response'])
            except BaseException:
                # A late response must never be consumed as the next request.
                await self.close()
                raise

    async def close(self):
        if self.process is None or self.returncode is not None:
            return
        try:
            try:
                self.process.terminate()
            except ProcessLookupError:
                pass
            try:
                await asyncio.wait_for(self.process.wait(), 5)
            except TimeoutError:
                try:
                    self.process.kill()
                except ProcessLookupError:
                    pass
                await asyncio.wait_for(self.process.wait(), 5)
        except Exception as error:
            self.cleanup_error = f'{type(error).__name__}: {error}'

    async def __aexit__(self, *_):
        await self.close()
