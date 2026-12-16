"""Bridge authored Scene window dimensions to shared raster patch planning."""
from __future__ import annotations

from functools import lru_cache
from math import isfinite

from . import scene_logic
from .scene_uv_coordinates import roundtrip_edges


@lru_cache(maxsize=128)
def _shared_plan(source, size, edges, scale, mode, fill, max_side, max_pixels, uv):
    try:
        return scene_logic.call('window-geometry', {
            'source': source, 'size': size, 'edges': edges, 'scale': scale,
            'mode': mode, 'fill': fill, 'max_side': max_side, 'max_pixels': max_pixels,
            'uv': roundtrip_edges(uv),
        })
    except ValueError as error:
        messages = {
            'InvalidWindowPixels': 'スライス画像の各寸法は整数ピクセルで指定してください。',
            'InvalidBase': 'スライス画像の幅・高さが有効範囲外か、中央領域が1px未満です。',
            'InvalidEdges': 'スライス画像の方式に対応する分割幅を指定してください。',
            'InvalidMode': 'スライス画像の方式はnine、horizontal、verticalで指定してください。',
            'InvalidFill': 'スライス画像の描画方式はrepeat/stretchで指定してください。',
            'InvalidScale': 'スライス画像の倍率は0.02〜32の有限数で指定してください。',
            'InvalidOutput': '倍率適用後も中央領域を1px以上確保してください。',
            'OutputLimit': 'スライス画像の倍率適用後の描画サイズが上限を超えています。',
            'InvalidCrop': 'スライス画像の分割幅は元画像の中央1px以上を確保してください。',
        }
        message = messages.get(str(error))
        if message is None:
            raise
        raise ValueError(message) from error


def window_plan(source_size, record, *, max_side, max_pixels):
    from .scene_uv import normalized_uv

    uv = normalized_uv(record['uv']) if 'source' not in record and record.get('uv') is not None else None
    size, borders = record.get('size'), record.get('slice')
    size_keys = ('width', 'height')
    border_keys = ('left', 'right', 'top', 'bottom')
    if not isinstance(size, dict) or set(size) != set(size_keys):
        raise ValueError('スライス画像のsizeにはwidth/heightが必要です。')
    if not isinstance(borders, dict) or set(borders) != set(border_keys):
        raise ValueError('スライス画像のsliceにはleft/right/top/bottomが必要です。')
    values = (*size.values(), *borders.values())
    if any(type(v) not in (int, float) or (type(v) is float and not isfinite(v)) for v in values):
        raise ValueError('スライス画像の各寸法は整数ピクセルで指定してください。')
    scale = record.get('sx', 1), record.get('sy', 1)
    if any(type(v) not in (int, float) or (type(v) is float and not isfinite(v)) for v in scale):
        raise ValueError('スライス画像の倍率は0.02〜32の有限数で指定してください。')
    mode = record.get('slice_mode', 'nine')
    fill = record.get('fill', 'repeat')
    if not isinstance(mode, str):
        raise ValueError('スライス画像の方式はnine、horizontal、verticalで指定してください。')
    if not isinstance(fill, str):
        raise ValueError('スライス画像の描画方式はrepeat/stretchで指定してください。')
    return _shared_plan(tuple(source_size), tuple(size[key] for key in size_keys),
                        tuple(borders[key] for key in border_keys), scale, mode, fill,
                        max_side, max_pixels, uv)
