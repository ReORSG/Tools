"""Isometric image placement parity with the original scene_ui_editor.pyw.

The isometric transform locates a sprite; it does not shear or warp the sprite.
The origin stays at the scene centre, and positive scene Y points upward.
"""
from __future__ import annotations

import math
from functools import lru_cache
from typing import Any

from . import scene_logic

ISO_FIELDS = frozenset({'x', 'y', 'z', 'tile_width', 'tile_height', 'snap'})


@lru_cache(maxsize=128)
def _project(grid, tile, world=None):
    return scene_logic.call('isometric-project', {'grid': grid, 'tile': tile, 'snap': False, 'world': world})


def to_world(x: float, y: float, z: float, tile_width: float, tile_height: float) -> tuple[float, float]:
    return tuple(_project((x, y, z), (tile_width, tile_height))['world'])


def from_world(px: float, py: float, z: float, tile_width: float, tile_height: float) -> tuple[float, float]:
    x, y, _ = _project((0, 0, z), (tile_width, tile_height), (px, py))['grid']
    return x, y


def validate_image_isometric(record: dict[str, Any], label: str, image: bool) -> list[str]:
    if 'isometric' not in record:
        return []
    if not image:
        return [f'{label}: 等角座標は画像にのみ指定できます。']
    data = record['isometric']
    if not isinstance(data, dict) or set(data) != ISO_FIELDS:
        return [f'{label}.isometric: x/y/z/tile_width/tile_height/snap の6項目が必要です。']
    if type(data['snap']) is not bool:
        return [f'{label}.isometric.snapは真偽値で指定してください。']
    for key in ('x', 'y', 'z', 'tile_width', 'tile_height'):
        if type(data[key]) not in (int, float) or (type(data[key]) is float and not math.isfinite(data[key])):
            return [f'{label}.isometric.{key}は有限数で指定してください。']
    try:
        _project((data['x'], data['y'], data['z']), (data['tile_width'], data['tile_height']))
    except ValueError as error:
        detail = {'Coordinate': '座標は±100000の範囲で指定してください。',
                  'TileSize': 'タイル幅と高さは1～4096で指定してください。'}.get(str(error))
        return [f'{label}.isometric: {detail or error}']
    # Do not reproject px/py in validation: existing scene files can have
    # already-rounded positions. The editor updates the two coordinate forms.
    return []
