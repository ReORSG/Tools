"""Pixel-accurate Scene UV editing, independent of WebView rendering.

Numeric contract follows the supplied scene_ui_editor.pyw functions
validate_uv_rect, uv_json_to_rect, uv_rect_to_json (top-left, half-open
pixel rectangle; normalized UV rounded to ten decimal places).
"""
from __future__ import annotations

import base64
import io
import math
from pathlib import Path
from typing import Any

from PIL import Image

from .scene_render import _asset_path, MAX_SOURCE_PIXELS, MAX_OUTPUT_PIXELS, MAX_IMAGE_SIDE
from .scene_uv_coordinates import convert
from .scene_windows import window_plan

PREVIEW_MAX_SIDE = 1400
PREVIEW_MAX_PIXELS = 1_400_000
UV_KEYS = ('u0', 'v0', 'u1', 'v1')
RECT_KEYS = ('x', 'y', 'w', 'h')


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


def _rect_from_object(raw: Any, size: tuple[int, int]) -> tuple[int, int, int, int]:
    if isinstance(raw, dict) and set(raw) == set(RECT_KEYS):
        raw = [raw[key] for key in RECT_KEYS]
    return validate_uv_rect(raw, size)


def uv_action(root: Path, payload: dict) -> dict:
    """Read an explicitly selected asset; return authoritative integer/UV coordinates.

    Action `load` includes a bounded preview PNG (never the full original image
    when large). Other actions transfer only numeric data.
    """
    operation = payload.get('action')
    if operation not in ('load', 'from_uv', 'from_pixels'):
        raise ValueError('UV編集操作が不正です。')
    path = _asset_path(root, payload.get('file'), suffixes=('.png', '.jpg', '.jpeg', '.webp'))
    with Image.open(path) as source:
        size = source.size
        if size[0] < 1 or size[1] < 1 or size[0] * size[1] > MAX_SOURCE_PIXELS:
            raise ValueError('元画像の画素数が上限を超えています。')
        if operation == 'from_pixels':
            rect = _rect_from_object(payload.get('rect'), size)
        elif payload.get('uv') is not None:
            rect = uv_json_to_rect(payload['uv'], size)
        else:
            rect = (0, 0, *size)
        result = {'width': size[0], 'height': size[1], 'rect': dict(zip(RECT_KEYS, rect)),
                  'uv': uv_rect_to_json(rect, size)}
        if operation == 'load':
            image = source.convert('RGBA')
            image.thumbnail((PREVIEW_MAX_SIDE, PREVIEW_MAX_SIDE),
                            getattr(Image, 'Resampling', Image).BICUBIC)
            if image.width * image.height > PREVIEW_MAX_PIXELS:
                scale = math.sqrt(PREVIEW_MAX_PIXELS / (image.width * image.height))
                image = image.resize((max(1, round(image.width * scale)),
                                      max(1, round(image.height * scale))))
            output = io.BytesIO()
            image.save(output, format='PNG')
            result.update({'image': 'data:image/png;base64,' + base64.b64encode(output.getvalue()).decode('ascii'),
                           'preview_width': image.width, 'preview_height': image.height})
    return result


def _record_uv_errors(root, group, reference, item, issues):
    variants = (item.get('state', {}) if group in ('button', 'toggle button')
                else {'single': item})
    if not isinstance(variants, dict):
        return
    for variant_name, record in variants.items():
        if group == 'window' or not isinstance(record, dict) or 'uv' not in record:
            continue
        label = f'{reference}.{variant_name}'
        try:
            path = _asset_path(root, record.get('file'),
                               suffixes=('.png', '.jpg', '.jpeg', '.webp'))
            with Image.open(path) as source:
                uv_json_to_rect(record['uv'], source.size)
        except (OSError, ValueError, TypeError, Image.DecompressionBombError) as error:
            issues.append(f'{label}: {error}')
    if group == 'window':
        try:
            source = _asset_path(root, item.get('file'),
                                 suffixes=('.png', '.jpg', '.jpeg', '.webp'))
            with Image.open(source) as image:
                source_size = image.size
                if item.get('uv') is not None and image.width * image.height > MAX_SOURCE_PIXELS:
                    raise ValueError('元画像の画素数が上限を超えています。')
            uv = normalized_uv(item['uv']) if item.get('uv') is not None else None
            window_plan(source_size, item, max_side=MAX_IMAGE_SIDE,
                        max_pixels=MAX_OUTPUT_PIXELS, uv=uv)
        except (OSError, ValueError, TypeError, Image.DecompressionBombError) as error:
            issues.append(f'{reference}: {error}')


def document_uv_errors(root: Path, document: dict) -> list[str]:
    """Validate file-aware Scene numbers before any document replacement.

    Applied to image, background, button/toggle states, and nine-slice geometry.
    Never fix or silently clamp authored values.
    """
    issues: list[str] = []
    assets = document.get('assets', {})
    if not isinstance(assets, dict):
        return issues
    ui = assets.get('ui', {})
    if not isinstance(ui, dict):
        return issues
    for group in ('image', 'button', 'toggle button', 'window', 'background'):
        entries = (assets.get('background', {}) if group == 'background'
                   else ui.get(group, {}))
        if not isinstance(entries, dict):
            continue
        for name, item in entries.items():
            if not isinstance(item, dict):
                continue
            _record_uv_errors(root, group, f'{group}.{name}', item, issues)
    from .scene_features import iter_scene_widgets
    for reference, group, item, depth in iter_scene_widgets(document):
        if depth and group != 'animation':
            _record_uv_errors(root, group, reference, item, issues)
    # Check both new state references and geometries, including event-added buttons.
    from .scene_buttons import iter_buttons, repeat_geometry, appearance_errors, STATE_KEYS
    from .scene_render import _source_image
    for label, record in iter_buttons(document):
        if not ('repeat_width' in record or 'press_scale' in record) or appearance_errors(record):
            continue
        states = record.get('state')
        if not isinstance(states, dict):
            continue
        for key in STATE_KEYS:
            part = states.get(key)
            if not isinstance(part, dict):
                continue
            try:
                edge = _source_image(root, part)
                if 'repeat_width' in record:
                    tile = _source_image(root, part['repeat'])
                    layout = part.get('edge_layout')
                    right_size = _source_image(root, layout['right']).size if layout and layout['mode'] == 'separate' else None
                    repeat_geometry(edge.size, tile.size, record['repeat_width'], layout, right_size)
                elif edge.width * edge.height > MAX_OUTPUT_PIXELS:
                    raise ValueError('画像の実寸描画が上限を超えています。')
            except (OSError, ValueError, TypeError, KeyError, Image.DecompressionBombError) as error:
                issues.append(f'{label}.{key}: {error}')
    return issues
