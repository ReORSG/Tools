"""Connection to the native SceneLogic bridge."""
from __future__ import annotations

import atexit
import json
import os
from functools import lru_cache
from pathlib import Path
import platform
import subprocess
import sys
from threading import Lock

from engines.json_encoding import compact_json_bytes

MANIFEST = Path(__file__).resolve().parent.parent / 'Cargo.toml'


def bundled_path(binary: str = 'scene-tools-bridge') -> Path:
    name = f'{binary}.exe' if sys.platform == 'win32' else binary
    return Path('native') / f'{sys.platform}-{platform.machine().lower()}' / name


def resolve_native_binary(binary: str, manifest: Path, override: str, root: Path = MANIFEST.parent) -> Path:
    configured = os.environ.get(override)
    if configured:
        return Path(configured).expanduser().resolve(strict=True)
    bundled = root / bundled_path(binary)
    if bundled.is_file():
        return bundled
    result = subprocess.run(('cargo', 'build', '--offline', '--locked', '--manifest-path', str(manifest),
                             '--bin', binary, '--message-format=json-render-diagnostics'),
                            cwd=root, capture_output=True, check=False,
                            creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
    if result.returncode:
        raise ValueError(f'{binary} build failed: '+result.stderr.decode('utf-8', errors='replace'))
    for line in result.stdout.splitlines():
        message = json.loads(line)
        if message.get('reason') == 'compiler-artifact' and message.get('target', {}).get('name') == binary:
            if executable := message.get('executable'):
                return Path(executable)
    raise ValueError(f'{binary} binary was not produced')


@lru_cache(maxsize=1)
def binary_path() -> Path:
    return resolve_native_binary('scene-tools-bridge', MANIFEST, 'SCENE_LOGIC_BINARY')


_PREVIEW_OPERATIONS = frozenset({
    'scene-asset-path', 'resolve-scene-material-paths', 'animation-sheet-plan',
    'animation-raster-frames', 'animation-bone-draws', 'animation-widget-matrices',
    'pose-cache-preimage', 'animation-sprite-bounds', 'animation-movement-layouts',
    'atlas-frame-geometry', 'atlas-restore-batch', 'resolve-animation-dependencies',
    'resolve-atlas-texture',
})
_worker_lock = Lock()
_worker = None


def _stop_worker():
    global _worker
    process, _worker = _worker, None
    if process is not None:
        with process:
            if process.poll() is None:
                process.kill()


@atexit.register
def close_preview_worker():
    with _worker_lock:
        _stop_worker()


def _preview_request(binary: str, operation: str, payload: bytes):
    global _worker
    with _worker_lock:
        if _worker is None or _worker.poll() is not None or _worker.args[0] != binary:
            _stop_worker()
            _worker = subprocess.Popen(
                (binary, '--preview-worker'), stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL, cwd=MANIFEST.parent,
                creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0),
            )
        try:
            _worker.stdin.write(f'{operation} {len(payload)}\n'.encode('ascii'))
            _worker.stdin.write(payload)
            _worker.stdin.flush()
            header = _worker.stdout.readline(64)
            status, _, length = header.rstrip(b'\n').partition(b' ')
            if status not in (b'ok', b'error') or not length.isdigit() or not header.endswith(b'\n'):
                raise OSError('Invalid Scene preview response')
            body = _worker.stdout.read(int(length))
            if len(body) != int(length):
                raise OSError('Incomplete Scene preview response')
        except OSError:
            _stop_worker()
            raise
    if status == b'error':
        raise ValueError(body.decode('utf-8', errors='replace').strip())
    return json.loads(body)


def call(operation: str, document: dict | list | bytes):
    try:
        command = (str(binary_path()), operation)
        payload = document if isinstance(document, bytes) else compact_json_bytes(document)
        if operation in _PREVIEW_OPERATIONS and len(payload) <= 8_000_000:
            try:
                return _preview_request(command[0], operation, payload)
            except OSError:
                # Only read-only calls can be replayed after a broken pipe.
                pass
        process = subprocess.run(
            command,
            input=payload,
            capture_output=True, check=False,
            creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0),
            cwd=MANIFEST.parent,
        )
    except OSError as error:
        raise ValueError(f'SceneLogic could not start: {error}') from error
    if process.returncode:
        raise ValueError(process.stderr.decode('utf-8', errors='replace').strip())
    return json.loads(process.stdout)
