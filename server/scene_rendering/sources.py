"""Resolve original Scene materials and extract source sprites."""
from __future__ import annotations

from pathlib import Path
from typing import Any

from PIL import Image

from .. import bridge, raster_bridge
from ..paths import checked_path, scene_asset_path, scene_preview_material_path
from ..scene_uv_coordinates import normalized_uv, uv_json_to_rect
from .limits import MAX_OUTPUT_PIXELS


def _asset_path(root: Path, raw: Any, *, suffixes: tuple[str, ...] | None = None) -> Path:
    if not isinstance(raw, str) or not raw.strip() or len(raw) > 4096:
        raise ValueError('アセットの参照パスが不正です。')
    normalized = scene_asset_path(raw.replace('\\', '/'))
    extension = Path(normalized).suffix.lower()
    if extension in ('.png', '.jpg', '.plist', '.exportjson'):
        normalized = scene_preview_material_path(root, normalized)
    target = checked_path(root, 'image' if extension in ('.png','.jpg','.jpeg','.webp') else
                          'atlas' if extension == '.plist' else 'motion', normalized, must_exist=True)
    if suffixes and target.suffix.lower() not in suffixes:
        raise ValueError('この項目では指定された素材形式を使用できません。')
    return target


def _load_source_atlas(root: Path, plist: Path, *, decoded=None, geometry=None, runtime: bool = False):
    """Use only original, in-root atlas/texture dependencies."""
    from ..storage import safe_relative
    from ..paths import is_generated_path
    relative = plist.relative_to(root.resolve()).as_posix()
    _asset_path(root, './' + relative, suffixes=('.plist',))
    atlas = bridge.viewer_core.load_atlas(plist, decoded=decoded, geometry=geometry, runtime=runtime)
    try:
        texture = atlas.texture_path.relative_to(root.resolve()).as_posix()
    except ValueError as exc:
        raise ValueError('plistのテクスチャはassets配下に必要です。') from exc
    if not texture.startswith('assets/') or is_generated_path(texture):
        raise ValueError('plistの生成テクスチャは使用できません。')
    safe_relative(root, texture, must_exist=True)
    return atlas


def window_source_size(root: Path, record: dict, *, suffixes=('.png', '.jpg')) -> tuple[int, int]:
    source = _asset_path(root, record.get('file'), suffixes=suffixes)
    return raster_bridge.open_image(source, metadata_only=True)


def _source_image(root: Path, record: dict, *, crop: bool = True) -> Image.Image:
    if 'source' in record:
        source = record['source']
        if not isinstance(source, dict) or set(source) != {'type', 'plist', 'sprite'} or source.get('type') != 'plist_sprite':
            raise ValueError('Sprite参照形式が正しくありません。')
        plist = _asset_path(root, source.get('plist'), suffixes=('.plist',))
        sprite = source.get('sprite')
        if not isinstance(sprite, str) or not sprite or len(sprite) > 512:
            raise ValueError('Sprite名が不正です。')
        atlas = _load_source_atlas(root, plist, runtime=True)
        frame = next((f for f in atlas.frames if f.name == sprite), None)
        if frame is None:
            raise ValueError('指定したSpriteがplistに存在しません。')
        if frame.source_width * frame.source_height > MAX_OUTPUT_PIXELS:
            raise ValueError('Spriteの復元サイズが上限を超えています。')
        from ..scene_atlas import restore_sprite
        return restore_sprite(atlas.image, frame)
    source = _asset_path(root, record.get('file'), suffixes=('.png','.jpg','.jpeg','.webp'))
    result = raster_bridge.open_image(source)
    uv = record.get('uv')
    if crop and uv is not None:
        # Single authoritative numeric contract, equivalent to source Scene GUI.
        x, y, w, h = uv_json_to_rect(uv, result.size)
        result = result.crop((x, y, x + w, y + h))
    return result


def repeat_raster_inputs(root: Path, state: dict):
    layout = state.get('edge_layout')
    right = layout['right'] if layout and layout['mode'] == 'separate' else None
    parts = (state, state['repeat'], right)
    images = tuple(_source_image(root, part, crop=False) if part is not None else None for part in parts)
    uvs = tuple(normalized_uv(part['uv']) if part is not None and 'source' not in part
                and part.get('uv') is not None else None for part in parts)
    return images, uvs, layout
