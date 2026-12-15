"""Explicit PNG export for atlas sprites and character-animation snapshots.

This restores two output operations of the original plist_texture_viewer.py;
source files are never modified. Exports are created without overwriting files.
"""
from __future__ import annotations

import io
import os
import re
from pathlib import Path
from PIL import Image

from . import bridge
from .storage import safe_relative
from engines.motion.animation import viewer_core

EXPORT_FOLDER = 'out/viewer'
MAX_EXPORT_BYTES = 24 * 1024 * 1024


def _safe_file_label(text: str) -> str:
    if not isinstance(text, str) or not text:
        return 'export'
    label = re.sub(r'[^\w.-]+', '_', text, flags=re.UNICODE).strip('._')[:90]
    return label or 'export'


def save_png(root: Path, png: bytes, label: str) -> dict:
    if not isinstance(png, bytes) or len(png) > MAX_EXPORT_BYTES:
        raise ValueError('画像の容量が上限を超えています。')
    with Image.open(io.BytesIO(png)) as image:
        if image.format != 'PNG' or image.width * image.height > 40_000_000:
            raise ValueError('PNG画像の形式が不正です。')
        size = [image.width, image.height]
    name = _safe_file_label(label)
    folder = safe_relative(root, EXPORT_FOLDER + '/marker').parent
    folder.mkdir(parents=True, exist_ok=True)
    for suffix in range(1, 10000):
        relative = f'{EXPORT_FOLDER}/{name}{"" if suffix == 1 else "_" + str(suffix)}.png'
        target = safe_relative(root, relative)
        try:
            with target.open('xb') as handle:
                handle.write(png)
                handle.flush()
                os.fsync(handle.fileno())
            return {'path': relative, 'bytes': len(png), 'width': size[0], 'height': size[1]}
        except FileExistsError:
            continue
    raise ValueError('画像ファイル名の空き番号がありません。')


def export_sprite(root: Path, source: Path, name: str) -> dict:
    if not isinstance(name, str) or len(name) > 500:
        raise ValueError('Sprite名の指定が不正です。')
    atlas = viewer_core.load_atlas(source)
    frame = next((item for item in atlas.frames if item.name == name), None)
    if frame is None:
        raise ValueError('選択したSpriteがありません。')
    image = viewer_core.extract_sprite(atlas.image, frame)
    with io.BytesIO() as sink:
        image.save(sink, 'PNG')
        data = sink.getvalue()
    return save_png(root, data, source.stem + '_' + name)


def export_motion(root: Path, source: Path, armature: str, motion: str, frame: int,
                  options: dict) -> dict:
    from .viewer_diagnostics import render_pose
    if not isinstance(armature, str) or not isinstance(motion, str) or not isinstance(frame, int):
        raise ValueError('Motionの指定が不正です。')
    for key in ('bounds', 'flip_uv_x', 'flip_uv_y', 'flip_screen_y'):
        if key in options and type(options[key]) is not bool:
            raise ValueError('プレビュー表示設定の形式が不正です。')
    hidden = options.get('hidden_names', '')
    if not isinstance(hidden, str) or len(hidden) > 8192:
        raise ValueError('非表示Bone名の形式が不正です。')
    hair = options.get('hair_layer', 'original')
    if not isinstance(hair, str) or hair not in {'original', 'swap', 'front', 'back'}:
        raise ValueError('髪表示設定が不正です。')
    data = render_pose(source, root / 'assets', armature, motion, frame,
                       bounds=options.get('bounds', False), flip_uv_x=options.get('flip_uv_x', False),
                       flip_uv_y=options.get('flip_uv_y', False),
                       flip_screen_y=options.get('flip_screen_y', False),
                       hair_layer=hair, hidden_names=hidden)
    return save_png(root, data, f'{source.stem}_{armature}_{motion}_{frame:04d}')
