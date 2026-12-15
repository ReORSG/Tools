"""Isometric image placement parity with the original scene_ui_editor.pyw.

The isometric transform locates a sprite; it does not shear or warp the sprite.
The origin stays at the scene centre, and positive scene Y points upward.
"""
from __future__ import annotations

import math
from typing import Any

ISO_DEFAULT_TILE_WIDTH = 128.0
ISO_DEFAULT_TILE_HEIGHT = 64.0
ISO_MAX_COORD = 100_000.0
ISO_MAX_TILE = 4096.0
ISO_FIELDS = frozenset({'x', 'y', 'z', 'tile_width', 'tile_height', 'snap'})


def _real(value: object, low: float, high: float, field: str) -> float:
    if type(value) not in (int, float) or not math.isfinite(value) or not low <= value <= high:
        raise ValueError(f'{field}は{low:g}～{high:g}の有限数で指定してください。')
    return float(value)


def to_world(x: float, y: float, z: float, tile_width: float, tile_height: float) -> tuple[float, float]:
    width = _real(tile_width, 1, ISO_MAX_TILE, 'tile_width')
    height = _real(tile_height, 1, ISO_MAX_TILE, 'tile_height')
    return (x - y) * width / 2.0, -(x + y) * height / 2.0 + z * height


def from_world(px: float, py: float, z: float, tile_width: float, tile_height: float) -> tuple[float, float]:
    width = _real(tile_width, 1, ISO_MAX_TILE, 'tile_width')
    height = _real(tile_height, 1, ISO_MAX_TILE, 'tile_height')
    diff = 2.0 * px / width
    summation = -2.0 * (py - z * height) / height
    return (diff + summation) / 2.0, (summation - diff) / 2.0


def validate_image_isometric(record: dict[str, Any], label: str, image: bool) -> list[str]:
    if 'isometric' not in record:
        return []
    if not image:
        return [f'{label}: 等角座標は画像にのみ指定できます。']
    data = record['isometric']
    if not isinstance(data, dict) or set(data) != ISO_FIELDS:
        return [f'{label}.isometric: x/y/z/tile_width/tile_height/snap の6項目が必要です。']
    try:
        for key in ('x', 'y', 'z'):
            _real(data[key], -ISO_MAX_COORD, ISO_MAX_COORD, key)
        for key in ('tile_width', 'tile_height'):
            _real(data[key], 1, ISO_MAX_TILE, key)
    except ValueError as exc:
        return [f'{label}.isometric.{exc}']
    if type(data['snap']) is not bool:
        return [f'{label}.isometric.snapは真偽値で指定してください。']
    # Do not reproject px/py in validation: existing scene files can have
    # already-rounded positions. The editor updates the two coordinate forms.
    return []
