"""Cache resolved models and prepare and rasterize Scene animation frames."""
from __future__ import annotations

import math
from functools import lru_cache
from pathlib import Path

from PIL import Image
from engines.motion.exportjson import exportjson_family, read_exportjson_document

from .. import bridge, scene_logic
from .limits import MAX_IMAGE_SIDE, MAX_OUTPUT_PIXELS, MAX_SCENE_WIDGET_JSON_BYTES
from .sources import _asset_path

BILINEAR = getattr(Image, 'Resampling', Image).BILINEAR


@lru_cache(maxsize=3)
def _ui_animation_cached(path: str, source_signature: tuple, scene_assets: Path | None):
    file = Path(path)
    data = read_exportjson_document(file, limit=MAX_SCENE_WIDGET_JSON_BYTES,
                                    expected_digest=source_signature[0][2])
    from engines.motion.animation import viewer_core
    if not isinstance(data.get('widgetTree'), dict):
        raise ValueError('Cocos Studio 2.x UIではありません。')
    model = viewer_core.parse_ui_export(file, data, scene_assets=scene_assets)
    viewer_core.resolve_widget_raster_paths(model)
    return model


def _ui_dependencies(path: Path, model) -> tuple[Path, ...]:
    # Loaded rasters and their pre-resolved paths must have the same signature.
    images = set(model.loaded_images)
    images.update(image for image in model.loose_paths.values() if image is not None
                  and image.suffix.casefold() in ('.png', '.jpg', '.jpeg'))
    return tuple(dict.fromkeys((path, path.parent, *model.loaded_plists, *sorted(images), *sorted(model.search_dirs))))


def _ui_model(path: Path, *, scene_assets: Path | None = None):
    file = str(path)
    source_signature = bridge.animation_dependency_signature((path,))
    model = _ui_animation_cached(file, source_signature, scene_assets)
    dependencies = _ui_dependencies(path, model)
    current = bridge.animation_dependency_signature(dependencies)
    if not bridge.same_animation_revision(getattr(model, '_dependency_fingerprint', current), current):
        # A reference image or plist changed but the ExportJson did not.
        _ui_animation_cached.cache_clear()
        model = _ui_animation_cached(file, source_signature, scene_assets)
        dependencies = _ui_dependencies(path, model)
        current = bridge.animation_dependency_signature(dependencies)
    if not bridge.same_animation_revision(source_signature, current[:1]):
        raise ValueError('読み込み中に ExportJson が変更されました。')
    model._dependency_fingerprint = current
    return model


def animation_source_signature(root: Path, file: Path) -> tuple[tuple[str, int, str | None], ...]:
    """Fingerprint authored animation and its actual referenced textures."""
    if exportjson_family(file) == 'ui':
        model = _ui_model(file, scene_assets=root / 'assets')
        dependencies = _ui_dependencies(file, model)
        signature = model._dependency_fingerprint
    else:
        model, signature = bridge._cached_model(file, root / 'assets', '', scene=True, with_signature=True)
        dependencies = bridge.armature_files(file, model)
    from ..paths import is_generated_path
    if any(is_generated_path(str(dep)) for dep in dependencies):
        raise ValueError('ExportJsonが生成素材を参照しています。元素材を指定してください。')
    return signature


@lru_cache(maxsize=40)
def _animation_bounds_cached(path: str, motion: str, root: Path,
                             dependencies: tuple) -> tuple[float,float,float,float]:
    """Use the source editor's stable motion bounds in world units (not a thumbnail)."""
    file=Path(path)
    from engines.motion.animation import viewer_core
    if exportjson_family(file) == 'ui':
        model=_ui_model(file, scene_assets=root / 'assets')
        if not any(m.name==motion for m in model.movements):
            raise ValueError('指定したUI Actionがありません。')
        bounds = (-model.width/2.0,-model.height/2.0,model.width/2.0,model.height/2.0)
    else:
        model=bridge._cached_model(file,root/'assets','', scene=True)
        movement=next((m for m in model.movements if m.name==motion),None)
        if movement is None:
            raise ValueError('指定したMotionが素材にありません。')
        bounds = viewer_core.pose_bounds(model,movement)
    if not bridge.same_animation_revision(dependencies, animation_source_signature(root, file)):
        raise ValueError('配置範囲の計算中にアニメーション素材が変更されました。')
    return bounds


def scene_animation_bounds(root: Path, record: dict) -> tuple[float,float,float,float]:
    file=_asset_path(root,record.get('file'),suffixes=('.exportjson','.json'))
    motion=record.get('key')
    if not isinstance(motion,str) or not motion:
        raise ValueError('Animationにはkeyが必要です。')
    return _animation_bounds_cached(str(file), motion, root, animation_source_signature(root, file))


def scene_animation_info(root: Path, record: dict) -> dict:
    path = _asset_path(root, record.get('file'), suffixes=('.exportjson', '.json'))
    animation_source_signature(root, path)
    if exportjson_family(path) == 'ui':
        model = _ui_model(path, scene_assets=root / 'assets')
        return {'movements': [{'name': m.name, 'duration': m.duration, 'fps': m.fps, 'loop': m.loop}
                              for m in model.movements], 'warnings': model.warnings}
    model = bridge._cached_model(path, root / 'assets', '', scene=True)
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
    model = (_ui_model(file, scene_assets=root / 'assets') if is_ui
             else bridge._cached_model(file, root / 'assets', '', scene=True))
    movement = next((m for m in model.movements if m.name == motion), None)
    if movement is None:
        raise ValueError('指定したUI Actionがありません。' if is_ui else '指定したMotionが素材にありません。')
    return {'model': model, 'movement': movement, 'is_ui': is_ui,
            'width': world_width, 'height': world_height, 'bounds': bounds,
            'raster_width': raster_width, 'raster_height': raster_height,
            'camera': ((x0+x1)/2, (y0+y1)/2)}


def animation_raster_frames(prepared: dict, start: int, count: int) -> list[int]:
    from engines.motion.animation import viewer_core

    frames = scene_logic.call('animation-raster-frames', {
        'start': start, 'count': count, 'duration': prepared['movement'].duration,
    })
    if prepared['is_ui']:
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
        prepared['bone_draws'] = viewer_core.armature_bone_draws(prepared['model'], prepared['movement'], frames)
    return frames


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
            *args, opaque_background=False, bone_draws=prepared['bone_draws'][frame], resample=BILINEAR)
    return frame_image
