"""Connection to the native SceneLogic bridge."""
from __future__ import annotations

import json
from pathlib import Path
import platform
import subprocess
import sys

from engines.json_encoding import compact_json_bytes

MANIFEST = Path(__file__).resolve().parent.parent / 'Cargo.toml'


def bundled_path(binary: str = 'scene-tools-bridge') -> Path:
    name = f'{binary}.exe' if sys.platform == 'win32' else binary
    return Path('native') / f'{sys.platform}-{platform.machine().lower()}' / name


def call(operation: str, document: dict | list | bytes):
    bundled = MANIFEST.parent / bundled_path()
    command = (str(bundled), operation) if bundled.is_file() else (
        'cargo', 'run', '--quiet', '--offline', '--locked', '--manifest-path',
        str(MANIFEST), '--', operation,
    )
    try:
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
