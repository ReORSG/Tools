"""Pixel-accurate Scene UV editing, independent of WebView rendering.

Numeric contract follows the supplied scene_ui_editor.pyw functions
validate_uv_rect, uv_json_to_rect, uv_rect_to_json (top-left, half-open
pixel rectangle; normalized UV rounded to ten decimal places).
"""
from __future__ import annotations

import base64
import math
from pathlib import Path
from typing import Any

from PIL import Image

from .scene_rendering.limits import MAX_OUTPUT_PIXELS
from .scene_rendering.sources import _asset_path, window_source_size
from .scene_uv_coordinates import (MAX_SOURCE_PIXELS, UV_KEYS, convert, normalized_uv, uv_json_to_rect,
                                   uv_rect_to_json, validate_uv_rect)
from . import raster_bridge
from .scene_windows import window_plan

PREVIEW_MAX_SIDE = 1400
PREVIEW_MAX_PIXELS = 1_400_000
RECT_KEYS = ('x', 'y', 'w', 'h')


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
    size = raster_bridge.open_image(path, metadata_only=True)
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
        image = raster_bridge.resize(raster_bridge.open_image(path), (PREVIEW_MAX_SIDE, PREVIEW_MAX_SIDE),
                                     cubic=True, thumbnail=True)
        if image.width * image.height > PREVIEW_MAX_PIXELS:
            scale = math.sqrt(PREVIEW_MAX_PIXELS / (image.width * image.height))
            image = raster_bridge.resize(image, (max(1, round(image.width * scale)),
                                                 max(1, round(image.height * scale))), cubic=True)
        output = raster_bridge.encode_png(image)
        result.update({'image': 'data:image/png;base64,' + base64.b64encode(output).decode('ascii'),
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
            uv_json_to_rect(record['uv'], raster_bridge.open_image(path, metadata_only=True))
        except (OSError, ValueError, TypeError, Image.DecompressionBombError) as error:
            issues.append(f'{label}: {error}')
    if group == 'window':
        try:
            source_size = window_source_size(root, item, suffixes=('.png', '.jpg', '.jpeg', '.webp'))
            window_plan(source_size, item)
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
    from .scene_rendering.sources import _source_image, repeat_raster_inputs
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
                if 'repeat_width' in record:
                    (edge, tile, right), uvs, layout = repeat_raster_inputs(root, part)
                    repeat_geometry(edge.size, tile.size, record['repeat_width'], layout,
                                    right.size if right is not None else None, uvs=uvs)
                else:
                    edge = _source_image(root, part)
                    if edge.width * edge.height > MAX_OUTPUT_PIXELS:
                        raise ValueError('画像の実寸描画が上限を超えています。')
            except (OSError, ValueError, TypeError, KeyError, Image.DecompressionBombError) as error:
                issues.append(f'{label}.{key}: {error}')
    return issues
