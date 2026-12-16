"""Scene v2 additive normal-button appearance contract.

A single cap is mirrored, two caps are cropped from one resolved image,
or each cap is resolved independently.
The central strip is tiled at native resolution and cropped at the right. The press scale is a transient
render transform, not a change to the stored layout or hit area.
"""
from __future__ import annotations

import math
from functools import lru_cache
from PIL import Image, ImageOps

from . import scene_logic

MIN_PRESS_SCALE = 0.02
DEFAULT_PRESS_SCALE = 0.9
MAX_WIDTH = 8192
STATE_KEYS = ('idle', 'on push')
EDGE_MODES = ('left', 'right', 'both', 'separate')

def valid_part(part):
    return isinstance(part, dict) and set(part) in ({'file'}, {'file', 'uv'}, {'source'})


def valid_press_scale(value):
    return (type(value) in (int, float) and MIN_PRESS_SCALE <= value <= 1
            and math.isfinite(value))


def valid_width(value):
    return type(value) is int and 1 <= value <= MAX_WIDTH


def valid_edge_layout(layout):
    if not isinstance(layout, dict):
        return False
    mode = layout.get('mode')
    if mode in ('left', 'right'):
        return set(layout) == {'mode'}
    if mode == 'separate':
        return set(layout) == {'mode', 'right'} and valid_part(layout['right'])
    return (mode == 'both' and set(layout) == {'mode', 'left', 'right'}
            and valid_width(layout['left']) and valid_width(layout['right']))


def appearance_errors(record):
    """Validate extensions without making legacy states stricter."""
    errors = []
    if 'press_scale' in record and not valid_press_scale(record['press_scale']):
        errors.append('press_scaleは0.02〜1の有限数で指定してください。')
    states = record.get('state')
    if not isinstance(states, dict):
        if 'repeat_width' in record or 'press_scale' in record:
            errors.append('状態別画像が不足しています。')
        return errors
    if 'repeat_width' in record and not valid_width(record['repeat_width']):
        errors.append('repeat_widthは1〜8192の整数で指定してください。')
    for key in STATE_KEYS:
        part = states.get(key)
        if not isinstance(part, dict):
            if 'repeat_width' in record or 'press_scale' in record:
                errors.append(f'{key}: 状態別画像が不足しています。')
            continue
        if 'repeat_width' in record:
            if not isinstance(part.get('repeat'), dict):
                errors.append(f'{key}: 反復素材repeatが必要です。')
            elif not valid_part(part['repeat']):
                errors.append(f'{key}: 反復素材はfile/uvまたはsourceで指定してください。')
            if 'edge_layout' in part and not valid_edge_layout(part['edge_layout']):
                errors.append(f'{key}: edge_layoutの方式または左右の幅が不正です。')
        elif 'repeat' in part or 'edge_layout' in part:
            errors.append(f'{key}: repeat/edge_layoutにはrepeat_widthが必要です。')
    return errors


def state_key(record, active):
    return 'on push' if active and 'press_scale' not in record else 'idle'


@lru_cache(maxsize=128)
def _shared_patches(edge_size, tile_size, width, mode, left, right, right_size, uvs):
    try:
        return scene_logic.call('button-geometry', {
            'edge': edge_size, 'repeat': tile_size, 'width': width,
            'mode': mode, 'left': left, 'right': right, 'right_texture': right_size, 'uvs': uvs,
        })
    except ValueError as error:
        labels = {
            'Crop': '端画像または反復画像の描画サイズが不正です。',
            'HeightMismatch': '端画像と反復画像の高さを一致させてください。',
            'SizeLimit': '可変長ボタンの描画サイズが上限を超えています。',
            'Edges': '端画像の左右の幅が不正です。',
            'EmptyMiddle': '可変長ボタンには左右の端に加えて中央1px以上が必要です。',
            'MissingRight': '右端画像が必要です。',
        }
        message = labels.get(str(error))
        if message is None:
            raise
        raise ValueError(message) from error


def _repeat_patches(edge_size, tile_size, width, layout, right_size, uvs=(None, None, None)):
    if not valid_width(width):
        raise ValueError('可変長ボタンの幅は1〜8192の整数で指定してください。')
    if layout is not None and not valid_edge_layout(layout):
        raise ValueError('端画像の方式または左右の幅が不正です。')
    if all(uv is None for uv in uvs) and right_size is not None and right_size[1] != edge_size[1]:
        raise ValueError('左端・右端・反復画像の高さを一致させてください。')
    layout = layout or {}
    mode = layout.get('mode', 'left')
    left, right = (layout['left'], layout['right']) if mode == 'both' else (None, None)
    return _shared_patches(tuple(edge_size), tuple(tile_size), width,
                           mode, left, right,
                           tuple(right_size) if right_size is not None else None, uvs)


def repeat_geometry(edge_size, tile_size, width, layout=None, right_size=None, *, uvs=(None, None, None)):
    return _repeat_patches(edge_size, tile_size, width, layout, right_size, uvs)[1][2]


def compose_repeat(edge: Image.Image, tile: Image.Image, width: int, layout=None,
                   right_edge: Image.Image | None = None, *, uvs=(None, None, None)) -> Image.Image:
    patches = _repeat_patches(edge.size, tile.size, width, layout, right_edge.size if right_edge is not None else None, uvs)
    _, top, _, bottom = patches[0][3]
    result = Image.new('RGBA', (width, bottom - top))
    sources = (edge, tile, right_edge)
    for role, x, span, crop, flip in patches:
        source = sources[role].crop(tuple(crop))
        if flip:
            source = ImageOps.mirror(source)
        if role != 1:
            result.paste(source, (x, 0))
            continue
        # Doubling avoids thousands of tiny paste calls for narrow strips.
        filled = min(span, source.width)
        result.paste(source.crop((0, 0, filled, source.height)), (x, 0))
        while filled < span:
            count = min(filled, span - filled)
            result.paste(result.crop((x, 0, x + count, source.height)), (x + filled, 0))
            filled += count
    return result


def iter_buttons(document):
    """Yield normal buttons, including nested toggle show assets (eight levels)."""
    assets = document.get('assets', {}) if isinstance(document, dict) else {}
    ui = assets.get('ui', {}) if isinstance(assets, dict) else {}
    if not isinstance(ui, dict):
        return

    def walk(group, record, label, depth):
        if not isinstance(record, dict):
            return
        if group == 'button':
            yield label, record
        if group != 'toggle button' or depth >= 8:
            return
        events = record.get('events', [])
        if not isinstance(events, list):
            return
        for index, event in enumerate(events):
            if not isinstance(event, dict) or event.get('type') != 'show':
                continue
            asset = event.get('asset')
            if isinstance(asset, dict):
                yield from walk(asset.get('group'), asset.get('data'),
                                f'{label}.events[{index}].asset.data', depth + 1)

    for group in ('button', 'toggle button'):
        entries = ui.get(group, {})
        if isinstance(entries, dict):
            for name, record in entries.items():
                yield from walk(group, record, f'ui.{group}.{name}', 0)
