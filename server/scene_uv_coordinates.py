"""Numeric connection to SceneLogic's UV conversion and rounding rules."""
from __future__ import annotations

import math
from functools import lru_cache
from typing import Any

from . import scene_logic

MAX_SOURCE_PIXELS = 40_000_000
UV_KEYS = ('u0', 'v0', 'u1', 'v1')


@lru_cache(maxsize=512)
def convert(mode, size, values):
    return tuple(scene_logic.call('uv-convert', {'mode': mode, 'size': size, 'values': values}))


def validate_uv_rect(rect: Any, image_size: tuple[int, int]) -> tuple[int, int, int, int]:
    if not isinstance(rect, (list, tuple)) or len(rect) != 4:
        raise ValueError('UV範囲は(X, Y, 幅, 高さ)の4整数で指定してください。')
    width, height = image_size
    if width < 1 or height < 1 or width * height > MAX_SOURCE_PIXELS:
        raise ValueError('元画像の画素数が上限を超えています。')
    if any(type(value) is not int for value in rect):
        raise ValueError('UV範囲は整数ピクセルで指定してください。')
    x, y, w, h = rect
    if x < 0 or y < 0 or w < 1 or h < 1 or x + w > width or y + h > height:
        raise ValueError(f'UV範囲が画像 {width}×{height} の内側に収まりません。')
    return x, y, w, h


def uv_rect_to_json(rect: Any, image_size: tuple[int, int]) -> dict[str, float]:
    pixels = validate_uv_rect(rect, image_size)
    return dict(zip(UV_KEYS, convert('from_pixels', tuple(image_size), pixels)))


def normalized_uv(raw: Any) -> tuple[float, float, float, float]:
    if not isinstance(raw, dict) or set(raw) != set(UV_KEYS):
        raise ValueError('uvにはu0、v0、u1、v1が必要です。')
    values: dict[str, float] = {}
    for key in UV_KEYS:
        number = raw[key]
        if type(number) not in (int, float, str):
            raise ValueError(f'{key}は0〜1の数値で指定してください。')
        try:
            converted = float(number)
        except (ValueError, OverflowError) as exc:
            raise ValueError(f'{key}は0〜1の数値で指定してください。') from exc
        if not math.isfinite(converted) or not 0 <= converted <= 1:
            raise ValueError(f'{key}は0〜1の数値で指定してください。')
        values[key] = converted
    if values['u1'] <= values['u0'] or values['v1'] <= values['v0']:
        raise ValueError('UVの終点は始点より大きくしてください。')
    return values['u0'], values['v0'], values['u1'], values['v1']


def uv_json_to_rect(raw: Any, image_size: tuple[int, int]) -> tuple[int, int, int, int]:
    uv = normalized_uv(raw)
    width, height = image_size
    if width < 1 or height < 1 or width * height > MAX_SOURCE_PIXELS:
        raise ValueError('元画像の画素数が上限を超えています。')
    try:
        return convert('from_uv', tuple(image_size), uv)
    except ValueError as error:
        if str(error) != 'PixelRect':
            raise
        raise ValueError(f'UV範囲が画像 {width}×{height} の内側に収まりません。') from error
