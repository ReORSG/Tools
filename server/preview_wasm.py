"""Build and locate the Scene preview module for the in-memory WebView."""
from __future__ import annotations

from functools import lru_cache
import json
from pathlib import Path
import subprocess

from .scene_logic import MANIFEST

PREVIEW_TARGET = 'scene-preview-clock'
MODULE_PATH = Path('native') / f'{PREVIEW_TARGET}.wasm'
TOOLS_TARGET = 'tools-preview'
TOOLS_MODULE_PATH = Path('native') / f'{TOOLS_TARGET}.wasm'


def build_preview_wasm(target: str = PREVIEW_TARGET, manifest: Path = MANIFEST) -> Path:
    command = ('cargo', 'build', '--offline', '--locked', '--release', '--target',
               'wasm32-unknown-unknown', '--bin', target, '--manifest-path', str(manifest),
               '--message-format=json-render-diagnostics')
    process = subprocess.run(command, cwd=MANIFEST.parent, capture_output=True, text=True,
                             encoding='utf-8', check=False)
    if process.returncode:
        raise RuntimeError(f'Scene preview WASM build failed:\n{process.stderr}\n{process.stdout}')
    for line in process.stdout.splitlines():
        message = json.loads(line)
        executable = message.get('executable')
        if (message.get('reason') == 'compiler-artifact'
                and message.get('target', {}).get('name') == target
                and executable and Path(executable).suffix == '.wasm'):
            return Path(executable)
    raise RuntimeError('Scene preview WASM build produced no preview module')


@lru_cache(maxsize=1)
def preview_wasm_bytes() -> bytes:
    bundled = MANIFEST.parent / MODULE_PATH
    return (bundled if bundled.is_file() else build_preview_wasm()).read_bytes()


@lru_cache(maxsize=1)
def tools_wasm_bytes() -> bytes:
    bundled = MANIFEST.parent / TOOLS_MODULE_PATH
    manifest = MANIFEST.parent / 'rust_core' / 'Cargo.toml'
    return (bundled if bundled.is_file() else build_preview_wasm(TOOLS_TARGET, manifest)).read_bytes()
