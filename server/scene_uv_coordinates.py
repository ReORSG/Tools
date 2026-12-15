"""Numeric connection to SceneLogic's UV conversion and rounding rules."""
from __future__ import annotations

from functools import lru_cache

from . import scene_logic


@lru_cache(maxsize=512)
def convert(mode, size, values):
    # A round-trip decimal preserves the caller's binary float at pixel half-ties.
    encoded = tuple(repr(value) for value in values) if mode == 'from_uv' else values
    return tuple(scene_logic.call('uv-convert', {'mode': mode, 'size': size, 'values': encoded}))
