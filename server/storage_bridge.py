"""Native filesystem adapter. Transfer file bytes directly through streams."""
from __future__ import annotations

from functools import lru_cache
import json
from pathlib import Path
import subprocess

from .scene_logic import resolve_native_binary

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / 'platform' / 'Cargo.toml'
BINARY = 'tools-storage'
CREATE_FLAGS = getattr(subprocess, 'CREATE_NO_WINDOW', 0)


@lru_cache(maxsize=1)
def binary_path() -> Path:
    return resolve_native_binary(BINARY, MANIFEST, 'TOOLS_STORAGE_BINARY', ROOT)


def invoke(operation: str, root: Path, *, content: bytes = b'', **parameters):
    header = json.dumps({'operation': operation, 'root': str(root.absolute()), **parameters},
                        ensure_ascii=False, allow_nan=False, separators=(',', ':')).encode('utf-8') + b'\n'
    try:
        result = subprocess.run((str(binary_path()),), input=header + content,
                                capture_output=True, check=False,
                                timeout=None if operation in ('quest_index', 'quest_title', 'quest_reorder', 'quest_create') else 120,
                                creationflags=CREATE_FLAGS)
    except subprocess.TimeoutExpired as error:
        raise ValueError(f'Tools storage timed out: {operation}') from error
    response, separator, payload = result.stdout.partition(b'\n')
    if result.returncode or not separator:
        raise ValueError('Tools storage did not return a response: ' + result.stderr.decode('utf-8', errors='replace'))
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
