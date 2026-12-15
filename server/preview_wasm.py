"""Build and locate the Scene preview module for the in-memory WebView."""
from __future__ import annotations

from functools import lru_cache
import json
from pathlib import Path
import subprocess

from .scene_logic import MANIFEST

MODULE_PATH = Path('native/scene-preview-clock.wasm')


def build_preview_wasm() -> Path:
    command = ('cargo', 'build', '--offline', '--locked', '--release', '--target',
               'wasm32-unknown-unknown', '--bin', 'scene-preview-clock',
               '--message-format=json-render-diagnostics')
    process = subprocess.run(command, cwd=MANIFEST.parent, capture_output=True, text=True,
                             encoding='utf-8', check=False)
    if process.returncode:
        raise RuntimeError(f'Scene preview WASM build failed:\n{process.stderr}\n{process.stdout}')
    for line in process.stdout.splitlines():
        message = json.loads(line)
        if message.get('reason') == 'compiler-artifact' and message.get('executable'):
            return Path(message['executable'])
    raise RuntimeError('Scene preview WASM build produced no executable')


@lru_cache(maxsize=1)
def preview_wasm_bytes() -> bytes:
    bundled = MANIFEST.parent / MODULE_PATH
    return (bundled if bundled.is_file() else build_preview_wasm()).read_bytes()
