"""Native filesystem adapter. Transfer file bytes directly through streams."""
from __future__ import annotations

import atexit
from functools import lru_cache
import json
from pathlib import Path
import subprocess
from threading import Lock, Timer

from .scene_logic import resolve_native_binary

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / 'platform' / 'Cargo.toml'
BINARY = 'tools-storage'
CREATE_FLAGS = getattr(subprocess, 'CREATE_NO_WINDOW', 0)
REQUEST_TIMEOUT = 120
_hash_lock = Lock()
_hash_worker = None


@lru_cache(maxsize=1)
def binary_path() -> Path:
    return resolve_native_binary(BINARY, MANIFEST, 'TOOLS_STORAGE_BINARY', ROOT)


def _stop_hash_worker():
    global _hash_worker
    process, _hash_worker = _hash_worker, None
    if process is not None:
        with process:
            if process.poll() is None:
                process.kill()


@atexit.register
def close_hash_worker():
    with _hash_lock:
        _stop_hash_worker()


def _hash_response(operation: str, header: bytes) -> bytes | None:
    global _hash_worker
    # A busy worker must not serialize other callers behind a large file.
    if not _hash_lock.acquire(blocking=False):
        return None
    try:
        binary = str(binary_path())
        if _hash_worker is None or _hash_worker.poll() is not None or _hash_worker.args[0] != binary:
            _stop_hash_worker()
            _hash_worker = subprocess.Popen((binary, '--hash-worker'), stdin=subprocess.PIPE,
                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, creationflags=CREATE_FLAGS)
        process = _hash_worker
        timed_out = False

        def expire():
            nonlocal timed_out
            timed_out = True
            process.kill()

        timer = Timer(REQUEST_TIMEOUT, expire)
        timer.start()
        try:
            process.stdin.write(header)
            process.stdin.flush()
            response = process.stdout.readline()
        finally:
            timer.cancel()
            timer.join()
            if timed_out:
                _stop_hash_worker()
                raise ValueError(f'Tools storage timed out: {operation}')
        if not response.endswith(b'\n'):
            _stop_hash_worker()
            return None
        return response
    except BrokenPipeError:
        _stop_hash_worker()
        return None
    finally:
        _hash_lock.release()


def invoke(operation: str, root: Path, *, content: bytes = b'', **parameters):
    header = json.dumps({'operation': operation, 'root': str(root.absolute()), **parameters},
                        ensure_ascii=False, allow_nan=False, separators=(',', ':')).encode('utf-8') + b'\n'
    if operation in ('hash', 'hash_batch') and not content and len(header) <= 64 * 1024:
        response = _hash_response(operation, header)
        if response is not None:
            return _decode(operation, response, b'')
    try:
        result = subprocess.run((str(binary_path()),), input=header + content,
                                capture_output=True, check=False,
                                timeout=None if operation in ('quest_index', 'quest_title', 'quest_reorder', 'quest_create') else REQUEST_TIMEOUT,
                                creationflags=CREATE_FLAGS)
    except subprocess.TimeoutExpired as error:
        raise ValueError(f'Tools storage timed out: {operation}') from error
    response, separator, payload = result.stdout.partition(b'\n')
    if result.returncode or not separator:
        raise ValueError('Tools storage did not return a response: ' + result.stderr.decode('utf-8', errors='replace'))
    return _decode(operation, response, payload)


def _decode(operation, response, payload):
    try:
        reply = json.loads(response)
    except (UnicodeError, ValueError) as error:
        raise ValueError('Tools storage response is invalid') from error
    if not reply.get('ok'):
        raise ValueError(reply.get('error', 'Tools storage failed'))
    if operation in ('audio', 'raster', 'framebuffer', 'atlas', 'image_decode', 'image_encode', 'gpu', 'blend', 'resize', 'affine', 'sprite_raster', 'font'):
        if len(payload) != reply['data'].get('size', 0):
            raise ValueError('Tools storage returned incomplete binary data')
        return reply['data'], payload
    if operation == 'read':
        if len(payload) != reply['data']['size']:
            raise ValueError('Tools storage returned incomplete file data')
        return payload
    if payload:
        raise ValueError('Unexpected Tools storage response payload')
    return reply['data']
