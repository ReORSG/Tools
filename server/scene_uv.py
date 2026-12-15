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

UV_JSON_DIGITS = 10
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
    width, height = image_size
    x, y, w, h = validate_uv_rect(rect, image_size)
    return {
        'u0': round(x / width, UV_JSON_DIGITS),
        'v0': round(y / height, UV_JSON_DIGITS),
        'u1': round((x + w) / width, UV_JSON_DIGITS),
        'v1': round((y + h) / height, UV_JSON_DIGITS),
    }


def uv_json_to_rect(raw: Any, image_size: tuple[int, int]) -> tuple[int, int, int, int]:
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
    width, height = image_size
    x0 = round(values['u0'] * width)
    y0 = round(values['v0'] * height)
    x1 = round(values['u1'] * width)
    y1 = round(values['v1'] * height)
    return validate_uv_rect((x0, y0, x1-x0, y1-y0), image_size)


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


def window_slice_mode(record: Any) -> str:
    mode = record if isinstance(record, str) else (record or {}).get('slice_mode', 'nine')
    if mode not in ('nine', 'horizontal', 'vertical'):
        raise ValueError('スライス画像の方式はnine、horizontal、verticalで指定してください。')
    return mode


def validate_window_spec(source_size: tuple[int, int], size: Any,
                         borders: Any, fill: Any, slice_mode: Any = 'nine') -> None:
    """Equivalent to the source GUI's validate_window_spec numeric contract."""
    if not isinstance(size, dict) or set(size) != {'width', 'height'}:
        raise ValueError('スライス画像のsizeにはwidth/heightが必要です。')
    if not isinstance(borders, dict) or set(borders) != {'left','right','top','bottom'}:
        raise ValueError('スライス画像のsliceにはleft/right/top/bottomが必要です。')
    width, height = size['width'], size['height']
    if any(type(v) not in (int, float) or not math.isfinite(v) or int(v) != v
           for v in (width, height, *borders.values())):
        raise ValueError('スライス画像の各寸法は整数ピクセルで指定してください。')
    width, height = int(width), int(height)
    if not (1 <= width <= 8192 and 1 <= height <= 8192):
        raise ValueError('スライス画像の幅・高さが有効範囲外です。')
    if fill not in ('repeat','stretch'):
        raise ValueError('スライス画像の描画方式はrepeat/stretchで指定してください。')
    mode = window_slice_mode(slice_mode)
    left,right,top,bottom = [int(borders[k]) for k in ('left','right','top','bottom')]
    sw, sh = source_size
    if mode == 'nine':
        if min(left,right,top,bottom) < 1 or left + right >= sw or top + bottom >= sh:
            raise ValueError('9スライスの分割幅は元画像の中央1px以上を確保してください。')
        if width < left + right + 1 or height < top + bottom + 1:
            raise ValueError('9スライスの出力寸法は中央1px以上を確保してください。')
    elif mode == 'horizontal':
        if left < 1 or right < 1:
            raise ValueError('左右3スライスの左・右分割幅は1px以上で指定してください。')
        if top != 0 or bottom != 0:
            raise ValueError('左右3スライスでは上・下分割は0にしてください。')
        if left + right >= sw:
            raise ValueError('左右3スライスの分割幅は元画像の中央1px以上を確保してください。')
        if width < left + right + 1:
            raise ValueError('左右3スライスの出力幅は中央1px以上を確保してください。')
    else:
        if top < 1 or bottom < 1:
            raise ValueError('上下3スライスの上・下分割幅は1px以上で指定してください。')
        if left != 0 or right != 0:
            raise ValueError('上下3スライスでは左・右分割は0にしてください。')
        if top + bottom >= sh:
            raise ValueError('上下3スライスの分割幅は元画像の中央1px以上を確保してください。')
        if height < top + bottom + 1:
            raise ValueError('上下3スライスの出力高さは中央1px以上を確保してください。')



def window_output_size(record: dict) -> tuple[int, int]:
    """Resolve the final raster size, not a transform of an already sliced image."""
    size = record['size']
    scales = (record.get('sx', 1), record.get('sy', 1))
    if any(type(v) not in (int, float) or not math.isfinite(v) or not 0.02 <= v <= 32
           for v in scales):
        raise ValueError('スライス画像の倍率は0.02〜32の有限数で指定してください。')
    width, height = (round(size[k] * scale) for k, scale in zip(('width', 'height'), scales))
    borders = record['slice']
    mode = window_slice_mode(record)
    if not (1 <= width <= MAX_IMAGE_SIDE and 1 <= height <= MAX_IMAGE_SIDE
            and width * height <= MAX_OUTPUT_PIXELS):
        raise ValueError('スライス画像の倍率適用後の描画サイズが上限を超えるか、1px未満です。')
    if mode in ('nine', 'horizontal') and width <= borders['left'] + borders['right']:
        raise ValueError('倍率適用後も横方向の中央領域を1px以上確保してください。')
    if mode in ('nine', 'vertical') and height <= borders['top'] + borders['bottom']:
        raise ValueError('倍率適用後も縦方向の中央領域を1px以上確保してください。')
    return width, height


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
            variants = (item.get('state', {}) if group in ('button', 'toggle button')
                        else {'single': item})
            if not isinstance(variants, dict):
                continue
            for variant_name, record in variants.items():
                if not isinstance(record, dict) or 'uv' not in record:
                    continue
                label = f'{group}.{name}.{variant_name}'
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
                        if item.get('uv') is not None:
                            _, _, w, h = uv_json_to_rect(item['uv'], source_size)
                            source_size = (w, h)
                    validate_window_spec(source_size, item.get('size'),
                                         item.get('slice'), item.get('fill', 'repeat'),
                                         item.get('slice_mode', 'nine'))
                    window_output_size(item)
                except (OSError, ValueError, TypeError, Image.DecompressionBombError) as error:
                    issues.append(f'window.{name}: {error}')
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
