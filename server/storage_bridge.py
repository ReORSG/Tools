"""Native filesystem adapter. Transfer file bytes directly through streams."""
from __future__ import annotations

from functools import lru_cache
import json
import os
from pathlib import Path
import subprocess

from .scene_logic import bundled_path

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / 'platform' / 'Cargo.toml'
BINARY = 'tools-storage'
CREATE_FLAGS = getattr(subprocess, 'CREATE_NO_WINDOW', 0)


@lru_cache(maxsize=1)
def binary_path() -> Path:
    override = os.environ.get('TOOLS_STORAGE_BINARY')
    if override:
        return Path(override).expanduser().resolve(strict=True)
    bundled = ROOT / bundled_path(BINARY)
    if bundled.is_file():
        return bundled
    result = subprocess.run(('cargo', 'build', '--offline', '--locked', '--manifest-path', str(MANIFEST),
                             '--bin', BINARY, '--message-format=json-render-diagnostics'),
                            cwd=ROOT, capture_output=True, check=False, creationflags=CREATE_FLAGS)
    if result.returncode:
        raise ValueError('Tools storage build failed: ' + result.stderr.decode('utf-8', errors='replace'))
    for line in result.stdout.splitlines():
        message = json.loads(line)
        if message.get('reason') == 'compiler-artifact' and message.get('target', {}).get('name') == BINARY:
            executable = message.get('executable')
            if executable:
                return Path(executable)
    raise ValueError('Tools storage binary was not produced')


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
