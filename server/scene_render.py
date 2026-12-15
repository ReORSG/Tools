"""Scene v2 preview raster extraction, based on the supplied scene_ui_editor.pyw.

Pure Python, no GUI or HTTP. The source documents remain untouched. The output is
only transient RGBA pixels for the WebView canvas. The scene still stores original
./assets/... references, never data URLs. UI positions use Cocos Y-up coordinates.
"""
from __future__ import annotations

import base64
import io
import math
from functools import lru_cache
from graphlib import TopologicalSorter
from pathlib import Path
from typing import Any

from PIL import Image
from engines.motion.exportjson import exportjson_family, read_exportjson_document

from .paths import checked_path, scene_asset_path
from . import bridge, scene_logic

MAX_SOURCE_PIXELS = 40_000_000
MAX_OUTPUT_PIXELS = 16_777_216
MAX_SCENE_WIDGET_JSON_BYTES = 12_000_000
MAX_IMAGE_SIDE = 8192
RESAMPLE = getattr(Image, 'Resampling', Image).BICUBIC
NEAREST = getattr(Image, 'Resampling', Image).NEAREST


def _asset_path(root: Path, raw: Any, *, suffixes: tuple[str, ...] | None = None) -> Path:
    if not isinstance(raw, str) or not raw.strip() or len(raw) > 4096:
        raise ValueError('アセットの参照パスが不正です。')
    normalized = scene_asset_path(raw.replace('\\', '/'))
    target = checked_path(root, 'image' if Path(normalized).suffix.lower() in ('.png','.jpg','.jpeg','.webp') else
                          'atlas' if Path(normalized).suffix.lower() == '.plist' else 'motion', normalized, must_exist=True)
    if suffixes and target.suffix.lower() not in suffixes:
        raise ValueError('この項目では指定された素材形式を使用できません。')
    return target


def _load_source_atlas(root: Path, plist: Path, *, decoded=None):
    """Use only original, in-root atlas/texture dependencies."""
    from .storage import safe_relative
    from .scene_source_migration import is_generated_path
    relative = plist.relative_to(root.resolve()).as_posix()
    _asset_path(root, './' + relative, suffixes=('.plist',))
    atlas = bridge.viewer_core.load_atlas(plist, decoded=decoded)
    try:
        texture = atlas.texture_path.relative_to(root.resolve()).as_posix()
    except ValueError as exc:
        raise ValueError('plistのテクスチャはassets配下に必要です。') from exc
    if not texture.startswith('assets/') or is_generated_path(texture):
        raise ValueError('plistの生成テクスチャは使用できません。')
    safe_relative(root, texture, must_exist=True)
    return atlas


def window_source_size(root: Path, record: dict) -> tuple[int, int]:
    source = _asset_path(root, record.get('file'), suffixes=('.png', '.jpg'))
    with Image.open(source) as image:
        if image.width * image.height > MAX_SOURCE_PIXELS:
            raise ValueError('画像の画素数が上限を超えています。')
        return image.size


def _source_image(root: Path, record: dict, *, crop: bool = True) -> Image.Image:
    if 'source' in record:
        source = record['source']
        if not isinstance(source, dict) or source.get('type') != 'plist_sprite':
            raise ValueError('Sprite参照形式が正しくありません。')
        plist = _asset_path(root, source.get('plist'), suffixes=('.plist',))
        sprite = source.get('sprite')
        if not isinstance(sprite, str) or not sprite or len(sprite) > 512:
            raise ValueError('Sprite名が不正です。')
        atlas = _load_source_atlas(root, plist)
        actual_mode = 'embedded' if atlas.texture_path == atlas.plist_path else 'external'
        if source.get('texture', actual_mode) != actual_mode:
            raise ValueError('plistのテクスチャ格納方式が素材と一致しません。')
        frame = next((f for f in atlas.frames if f.name == sprite), None)
        if frame is None:
            raise ValueError('指定したSpriteがplistに存在しません。')
        if frame.source_width * frame.source_height > MAX_OUTPUT_PIXELS:
            raise ValueError('Spriteの復元サイズが上限を超えています。')
        from .scene_atlas import restore_sprite
        return restore_sprite(atlas.image, frame)
    source = _asset_path(root, record.get('file'), suffixes=('.png','.jpg','.jpeg','.webp'))
    with Image.open(source) as decoded:
        if decoded.width * decoded.height > MAX_SOURCE_PIXELS:
            raise ValueError('画像の画素数が上限を超えています。')
        result = decoded.convert('RGBA')
    uv = record.get('uv')
    if crop and uv is not None:
        # Single authoritative numeric contract, equivalent to source Scene GUI.
        from .scene_uv import uv_json_to_rect
        x, y, w, h = uv_json_to_rect(uv, result.size)
        result = result.crop((x, y, x + w, y + h))
    return result


def _tile_native(tile: Image.Image, width: int, height: int) -> Image.Image:
    first_w, first_h = min(width, tile.width), min(height, tile.height)
    area = Image.new('RGBA', (width, height))
    area.paste(tile.crop((0, 0, first_w, first_h)), (0, 0))
    filled = first_w
    while filled < width:
        chunk = min(filled, width - filled)
        area.paste(area.crop((0, 0, chunk, first_h)), (filled, 0))
        filled += chunk
    filled = first_h
    while filled < height:
        chunk = min(filled, height - filled)
        area.paste(area.crop((0, 0, width, chunk)), (0, filled))
        filled += chunk
    return area


def _render_slice_region(tile: Image.Image, dest_size: tuple[int, int], fill: str,
                         tile_x: bool, tile_y: bool) -> Image.Image:
    width, height = dest_size
    if fill == 'stretch':
        return tile.resize((width, height), NEAREST)
    work = tile
    if not tile_x and work.width != width:
        work = work.resize((width, work.height), NEAREST)
    if not tile_y and work.height != height:
        work = work.resize((work.width, height), NEAREST)
    return _tile_native(work, width, height)


def _nine_slice(source: Image.Image, record: dict) -> Image.Image:
    from .scene_uv import normalized_uv
    from .scene_windows import window_plan
    uv = normalized_uv(record['uv']) if 'source' not in record and record.get('uv') is not None else None
    dimensions, patches = window_plan(source.size, record, max_side=MAX_IMAGE_SIDE,
                                      max_pixels=MAX_OUTPUT_PIXELS, uv=uv)
    result = Image.new('RGBA', tuple(dimensions), (0, 0, 0, 0))
    fill = record.get('fill', 'repeat')
    for origin, size, crop, tile_x, tile_y in patches:
        tile = source.crop(tuple(crop))
        dest_size = tuple(size)
        if tile.size != dest_size:
            tile = _render_slice_region(tile, dest_size, fill, tile_x, tile_y)
        result.paste(tile, tuple(origin))
    return result


@lru_cache(maxsize=3)
def _ui_animation_cached(path: str, mtime_ns: int):
    file = Path(path)
    data = read_exportjson_document(file, limit=MAX_SCENE_WIDGET_JSON_BYTES)
    from engines.motion.animation import viewer_core
    if not isinstance(data.get('widgetTree'), dict):
        raise ValueError('Cocos Studio 2.x UIではありません。')
    model = viewer_core.parse_ui_export(file, data)
    viewer_core.resolve_widget_raster_paths(model)
    return model


def _fingerprint(paths: tuple[Path, ...]) -> tuple[tuple[str, int, int], ...]:
    # Include the containing folders so that a previously missing sprite can
    # become visible after copying it into the source folder.
    entries = []
    for path in dict.fromkeys(paths):
        try:
            stat = path.stat()
            entries.append((str(path), stat.st_mtime_ns, stat.st_size))
        except OSError:
            entries.append((str(path), -1, -1))
    return tuple(entries)


def _ui_dependencies(path: Path, model) -> tuple[Path, ...]:
    # Loaded rasters and their pre-resolved paths must have the same signature.
    images = set(model.loaded_images)
    images.update(image for image in model.loose_paths.values() if image is not None
                  and image.suffix.casefold() in ('.png', '.jpg', '.jpeg'))
    return (path, path.parent, *model.loaded_plists, *sorted(images))


def _ui_model(path: Path):
    file = str(path)
    modified = path.stat().st_mtime_ns
    model = _ui_animation_cached(file, modified)
    dependencies = _ui_dependencies(path, model)
    current = _fingerprint(dependencies)
    if getattr(model, '_dependency_fingerprint', current) != current:
        # A reference image or plist changed but the ExportJson did not.
        _ui_animation_cached.cache_clear()
        model = _ui_animation_cached(file, modified)
        dependencies = _ui_dependencies(path, model)
        current = _fingerprint(dependencies)
    model._dependency_fingerprint = current
    return model


def animation_source_signature(root: Path, file: Path) -> tuple[tuple[str, int, int], ...]:
    """Fingerprint authored animation and its actual referenced textures."""
    folders = ()
    if exportjson_family(file) == 'ui':
        model = _ui_model(file)
        dependencies = _ui_dependencies(file, model)
    else:
        model = bridge._cached_model(file, root / 'assets', '')
        dependencies = bridge.armature_files(file, model)
        folders = tuple(sorted(model.search_dirs))
    from .scene_source_migration import is_generated_path
    if any(is_generated_path(str(dep)) for dep in dependencies):
        raise ValueError('ExportJsonが生成素材を参照しています。元素材を指定してください。')
    return _fingerprint((*dependencies, *folders))


@lru_cache(maxsize=40)
def _animation_bounds_cached(path: str, modified: int, motion: str, root: str,
                             dependencies: tuple) -> tuple[float,float,float,float]:
    """Use the source editor's stable motion bounds in world units (not a thumbnail)."""
    file=Path(path)
    from engines.motion.animation import viewer_core
    if exportjson_family(file) == 'ui':
        model=_ui_model(file)
        if not any(m.name==motion for m in model.movements):
            raise ValueError('指定したUI Actionがありません。')
        return (-model.width/2.0,-model.height/2.0,model.width/2.0,model.height/2.0)
    model=bridge._cached_model(file,Path(root)/'assets','')
    movement=next((m for m in model.movements if m.name==motion),None)
    if movement is None:
        raise ValueError('指定したMotionが素材にありません。')
    return viewer_core.pose_bounds(model,movement)


def scene_animation_bounds(root: Path, record: dict) -> tuple[float,float,float,float]:
    file=_asset_path(root,record.get('file'),suffixes=('.exportjson','.json'))
    motion=record.get('key')
    if not isinstance(motion,str) or not motion:
        raise ValueError('Animationにはkeyが必要です。')
    return _animation_bounds_cached(str(file),file.stat().st_mtime_ns,motion,str(root),
                                    animation_source_signature(root,file))


def scene_animation_info(root: Path, record: dict) -> dict:
    path = _asset_path(root, record.get('file'), suffixes=('.exportjson', '.json'))
    animation_source_signature(root, path)
    if exportjson_family(path) == 'ui':
        model = _ui_model(path)
        return {'movements': [{'name': m.name, 'duration': m.duration, 'fps': m.fps, 'loop': m.loop}
                              for m in model.movements], 'warnings': model.warnings}
    model = bridge._cached_model(path, root / 'assets', '')
    return {'movements': [{'name': m.name, 'duration': m.duration, 'fps': 60, 'loop': m.loop}
                          for m in model.movements], 'warnings': model.warnings}



def prepare_animation_raster(root: Path, record: dict) -> dict:
    """Resolve a motion and its native geometry ONCE per sheet, not per frame.

    The model and bound calculation are unchanged from scene_image. This
    context only contains transient objects and is never written to a scene.
    """
    file = _asset_path(root, record.get('file'), suffixes=('.exportjson', '.json'))
    motion = record.get('key')
    if not isinstance(motion, str) or not motion:
        raise ValueError('Animationにはkeyが必要です。')
    from engines.motion.animation import viewer_core
    bounds = scene_animation_bounds(root, record)
    x0, y0, x1, y1 = bounds
    world_width, world_height = max(1.0, x1-x0), max(1.0, y1-y0)
    if not all(math.isfinite(v) for v in bounds) or world_width > 1_000_000 or world_height > 1_000_000:
        raise ValueError('Animationの描画範囲が不正です。')
    raster_width, raster_height = math.ceil(world_width), math.ceil(world_height)
    if (raster_width > MAX_IMAGE_SIDE or raster_height > MAX_IMAGE_SIDE or
            raster_width * raster_height > MAX_OUTPUT_PIXELS):
        raise ValueError('アニメーションの実寸描画が上限を超えています。画質を下げずに表示を中止しました。')
    is_ui = exportjson_family(file) == 'ui'
    model = _ui_model(file) if is_ui else bridge._cached_model(file, root / 'assets', '')
    movement = next((m for m in model.movements if m.name == motion), None)
    if movement is None:
        raise ValueError('指定したUI Actionがありません。' if is_ui else '指定したMotionが素材にありません。')
    return {'model': model, 'movement': movement, 'is_ui': is_ui,
            'width': world_width, 'height': world_height, 'bounds': bounds,
            'raster_width': raster_width, 'raster_height': raster_height,
            'camera': ((x0+x1)/2, (y0+y1)/2)}


def animation_raster_frames(prepared: dict, start: int, count: int) -> list[int]:
    frames = scene_logic.call('animation-raster-frames', {
        'start': start, 'count': count, 'duration': prepared['movement'].duration,
    })
    if prepared['is_ui']:
        from engines.motion.animation import viewer_core
        nodes = viewer_core.widget_raster_nodes(prepared['model'])
        unique_frames = list(dict.fromkeys(frames))
        poses = scene_logic.call('animation-widget-matrices', {
            'layout': [prepared['model'].width, prepared['model'].height],
            'geometry': [node.geometry for node in nodes],
            'tracks': viewer_core.widget_raster_tracks(nodes, prepared['movement']),
            'frames': unique_frames,
        })
        prepared['widget_nodes'] = nodes
        prepared['widget_poses'] = dict(zip(unique_frames, poses))
    else:
        prepared['bone_draws'] = _animation_bone_draws(prepared, frames)
    return frames


def _animation_bone_draws(prepared: dict, frames: list[int]) -> dict:
    from engines.motion.animation import viewer_core
    bones = {bone.name: bone for bone in prepared['model'].bones}
    parents = {name: (bone.parent,) if bone.parent in bones else ()
               for name, bone in bones.items()}
    names = list(TopologicalSorter(parents).static_order())
    indices = {name: index for index, name in enumerate(names)}
    unique_frames = list(dict.fromkeys(frames))
    tracks = viewer_core.armature_raster_tracks(
        prepared['model'], [bones[name] for name in names], prepared['movement'], unique_frames)
    draws = scene_logic.call('animation-bone-draws', {
        'parents': [indices[parents[name][0]] if parents[name] else None for name in names],
        'tracks': tracks,
        'frames': unique_frames,
    })
    return {frame: dict(zip(names, ((tuple(matrix), tuple(color), display, z,
                                    tuple(blend) if blend is not None else None,
                                    tuple(sprite) if sprite is not None else None)
                                   for matrix, color, display, z, blend, sprite in pose)))
            for frame, pose in zip(unique_frames, draws)}


def render_animation_raster(prepared: dict, frame: int) -> Image.Image:
    """Return an uncompressed native-resolution RGBA frame (caller closes it)."""
    if type(frame) is not int or not 0 <= frame <= 50000:
        raise ValueError('AnimationのFrameが不正です。')
    from engines.motion.animation import viewer_core
    model, movement = prepared['model'], prepared['movement']
    args = (model, movement, frame, prepared['raster_width'],
            prepared['raster_height'], 1.0, prepared['camera'])
    if prepared['is_ui']:
        frame_image = viewer_core.render_ui_export(
            model, prepared['widget_nodes'], prepared['widget_poses'][frame], *args[3:])
    else:
        frame_image, _ = viewer_core.render_armature(
            *args, opaque_background=False, bone_draws=prepared['bone_draws'][frame])
    return frame_image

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
            from .scene_uv import normalized_uv
            layout = selected.get('edge_layout')
            right_source = layout['right'] if layout and layout['mode'] == 'separate' else None
            sources = (selected, selected['repeat'], right_source)
            images = [_source_image(root, source, crop=False) if source is not None else None
                      for source in sources]
            uvs = tuple(normalized_uv(source['uv']) if source is not None and 'source' not in source
                        and source.get('uv') is not None else None for source in sources)
            image=compose_repeat(images[0], images[1], record['repeat_width'], layout, images[2], uvs=uvs)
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
    output=io.BytesIO()
    image.save(output,format='PNG')
    return {'image':'data:image/png;base64,'+base64.b64encode(output.getvalue()).decode('ascii'),
            'width':width,'height':height,'preview_width':image.width,'preview_height':image.height,
            'approximation': False,
            'bounds': list(bounds) if group=='animation' else None}
