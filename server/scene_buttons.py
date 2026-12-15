"""Scene v2 additive normal-button appearance contract.

A single cap is mirrored, two caps are cropped from one resolved image,
or each cap is resolved independently.
The central strip is tiled at native resolution and cropped at the right. The press scale is a transient
render transform, not a change to the stored layout or hit area.
"""
from __future__ import annotations

import math
from PIL import Image, ImageOps

MIN_PRESS_SCALE = 0.02
DEFAULT_PRESS_SCALE = 0.9
MAX_WIDTH = 8192
MAX_PIXELS = 16_777_216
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


def edge_widths(edge_width, layout=None, right_width=None):
    """Resolve cap widths in pixels after UV cropping / Sprite restoration."""
    if layout is None:
        return edge_width, edge_width
    if not valid_edge_layout(layout):
        raise ValueError('端画像の方式または左右の幅が不正です。')
    if layout['mode'] == 'separate':
        if type(right_width) is not int or right_width < 1:
            raise ValueError('右端画像が必要です。')
        return edge_width, right_width
    if layout['mode'] != 'both':
        return edge_width, edge_width
    left, right = layout['left'], layout['right']
    if left + right > edge_width:
        raise ValueError(f'左右の端幅の合計は選択画像の幅{edge_width}px以下にしてください。')
    return left, right


def repeat_geometry(edge_size, tile_size, width, layout=None, right_size=None):
    ew, eh = edge_size
    tw, th = tile_size
    if not valid_width(width):
        raise ValueError('可変長ボタンの幅は1〜8192の整数で指定してください。')
    if eh != th:
        raise ValueError('端画像と反復画像の高さを一致させてください。')
    if right_size is not None and right_size[1] != eh:
        raise ValueError('左端・右端・反復画像の高さを一致させてください。')
    left, right = edge_widths(ew, layout, right_size[0] if right_size is not None else None)
    if width < left + right + 1:
        raise ValueError(f'可変長ボタンの幅は{left + right + 1}px以上必要です。')
    if eh > MAX_WIDTH or width * eh > MAX_PIXELS or min(ew, eh, tw, th) < 1:
        raise ValueError('可変長ボタンの描画サイズが上限を超えています。')
    return width - left - right


def compose_repeat(edge: Image.Image, tile: Image.Image, width: int, layout=None, right_edge: Image.Image | None = None) -> Image.Image:
    middle = repeat_geometry(edge.size, tile.size, width, layout, right_edge.size if right_edge is not None else None)
    left, right = edge_widths(edge.width, layout, right_edge.width if right_edge is not None else None)
    mode = layout['mode'] if layout else 'left'
    if mode == 'separate':
        left_image, right_image = edge, right_edge
    elif mode == 'both':
        left_image = edge.crop((0, 0, left, edge.height))
        right_image = edge.crop((edge.width - right, 0, edge.width, edge.height))
    elif mode == 'right':
        left_image, right_image = ImageOps.mirror(edge), edge
    else:
        left_image, right_image = edge, ImageOps.mirror(edge)
    result = Image.new('RGBA', (width, edge.height))
    result.paste(left_image, (0, 0))
    # Doubling avoids thousands of tiny paste calls for narrow strips.
    filled = min(middle, tile.width)
    result.paste(tile.crop((0, 0, filled, tile.height)), (left, 0))
    while filled < middle:
        count = min(filled, middle - filled)
        result.paste(result.crop((left, 0, left + count, edge.height)),
                     (left + filled, 0))
        filled += count
    result.paste(right_image, (width - right, 0))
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
