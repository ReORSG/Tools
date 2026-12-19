"""Scene v2 preview raster extraction, based on the supplied scene_ui_editor.pyw.

Native raster processing with a Python host. The source documents remain untouched. The output is
only transient RGBA pixels for the WebView canvas. The scene still stores original
./assets/... references, never data URLs. UI positions use Cocos Y-up coordinates.
"""
from __future__ import annotations

import base64
from pathlib import Path

from . import raster_bridge
from .scene_rendering.animation import (
    BILINEAR, _ui_model, animation_raster_frames, animation_source_signature,
    prepare_animation_raster, render_animation_raster, scene_animation_bounds,
    scene_animation_info,
)
from .scene_rendering.limits import MAX_IMAGE_SIDE, MAX_OUTPUT_PIXELS, MAX_SCENE_WIDGET_JSON_BYTES
from .scene_rendering.sources import _asset_path, _source_image, repeat_raster_inputs, window_source_size
from .scene_rendering.windows import _nine_slice
from .scene_uv_coordinates import MAX_SOURCE_PIXELS, normalized_uv, uv_json_to_rect


def scene_image(root: Path, group: str, record: object, state: str = 'normal', frame: int = 0, *, animation_max_side: int | None = None, require_native: bool = False) -> dict[str, object]:
    """Return preview image and authored dimensions for HTML Canvas.

    UI transforms, flipping, rotation and stacking are applied on Canvas; an
    original game pixel always occupies an authored scene unit at sx/sy=1.
    """
    if not isinstance(record, dict):
        raise ValueError('画像設定が不正です。')
    if group not in ('background','image','button','toggle button','window','animation'):
        raise ValueError('対象の種類が不正です。')
    if group in ('button','toggle button'):
        states=record.get('state')
        if not isinstance(states,dict):
            raise ValueError('ボタン状態が定義されていません。')
        from .scene_buttons import appearance_errors, state_key, compose_repeat
        if group == 'button':
            errors = appearance_errors(record)
            if errors:
                raise ValueError(errors[0])
        key=('on' if state=='active' else 'off') if group=='toggle button' else state_key(record, state == 'active')
        selected=states.get(key)
        if not isinstance(selected,dict):
            raise ValueError('ボタンの画像状態が不正です。')
        if group == 'button' and 'repeat_width' in record:
            (edge, tile, right), uvs, layout = repeat_raster_inputs(root, selected)
            image=compose_repeat(edge, tile, record['repeat_width'], layout, right, uvs=uvs)
        else:
            image=_source_image(root,selected)
    elif group=='animation':
        prepared = prepare_animation_raster(root, record)
        image = render_animation_raster(prepared, animation_raster_frames(prepared, frame, 1)[0])
        world_width, world_height = prepared['width'], prepared['height']
        bounds = prepared['bounds']

    else:
        image=_source_image(root,record,crop=group!='window')
        if group=='window':
            image=_nine_slice(image,record)
    width,height=(world_width,world_height) if group=='animation' else image.size
    if image.width*image.height>MAX_OUTPUT_PIXELS:
        raise ValueError('画像の実寸描画が上限を超えています。画質を下げずに表示を中止しました。')
    output=raster_bridge.encode_png(image)
    return {'image':'data:image/png;base64,'+base64.b64encode(output).decode('ascii'),
            'width':width,'height':height,'preview_width':image.width,'preview_height':image.height,
            'approximation': False,
            'bounds': list(bounds) if group=='animation' else None}
