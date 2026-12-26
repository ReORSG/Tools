"""Prepare native artifacts before timing the Node regression suite."""
import os
from pathlib import Path
import subprocess

from server.preview_wasm import build_preview_wasm
from server.scene_logic import binary_path


def run_scene_suite(filename: str) -> None:
    env = os.environ.copy()
    env['SCENE_PREVIEW_TEST_WASM'] = str(build_preview_wasm())
    env['SCENE_LOGIC_BINARY'] = str(binary_path())
    subprocess.run(
        ['node', '--test', str(Path(__file__).with_name(filename))],
        check=True, timeout=20, env=env,
    )
