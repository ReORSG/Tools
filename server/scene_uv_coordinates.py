"""Numeric connection to SceneLogic's UV conversion and rounding rules."""
from __future__ import annotations

from functools import lru_cache

from . import scene_logic


@lru_cache(maxsize=512)
def convert(mode, size, values):
    return tuple(scene_logic.call('uv-convert', {'mode': mode, 'size': size, 'values': values}))
