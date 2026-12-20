"""Locate and invoke the Tools Rust backend for editor operations."""
from __future__ import annotations

import os
from pathlib import Path

from .scene_logic import bundled_path


def selected_binary() -> Path | None:
    configured = os.environ.get('TOOLS_CORE_BINARY')
    if configured:
        return Path(configured).expanduser()
    bundled = Path(__file__).resolve().parents[1] / bundled_path('tools-core')
    return bundled if bundled.is_file() else None


def call(operation: str, data: dict, binary: Path | None = None):
    from rust_core.adapters.tools_core_bridge import invoke

    return invoke(operation, data, binary=binary if binary is not None else selected_binary())
