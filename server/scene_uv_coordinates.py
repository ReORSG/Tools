"""Numeric connection to SceneLogic's UV conversion and rounding rules."""
from __future__ import annotations

from functools import lru_cache

from . import scene_logic


def roundtrip_edges(values):
    # A round-trip decimal preserves the caller's binary float at pixel half-ties.
    return None if values is None else tuple(repr(value) for value in values)


@lru_cache(maxsize=512)
def convert(mode, size, values):
    encoded = roundtrip_edges(values) if mode == 'from_uv' else values
    return tuple(scene_logic.call('uv-convert', {'mode': mode, 'size': size, 'values': encoded}))
