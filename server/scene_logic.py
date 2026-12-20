"""Connection to the native SceneLogic bridge."""
from __future__ import annotations

import json
import os
from functools import lru_cache
from pathlib import Path
import platform
import subprocess
import sys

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


def call(operation: str, document: dict | list | bytes):
    try:
        command = (str(binary_path()), operation)
        process = subprocess.run(
            command,
            input=document if isinstance(document, bytes) else compact_json_bytes(document),
            capture_output=True, check=False,
            creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0),
            cwd=MANIFEST.parent,
        )
    except OSError as error:
        raise ValueError(f'SceneLogic could not start: {error}') from error
    if process.returncode:
        raise ValueError(process.stderr.decode('utf-8', errors='replace').strip())
    return json.loads(process.stdout)
