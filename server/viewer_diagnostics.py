"""Read-only per-frame Cocos 1.x pose and bone/sprite diagnostics.

The SceneLogic pose adapter is reused without modifying source animations.
Responses contain no filesystem absolute paths.
"""
from __future__ import annotations
from pathlib import Path
from .viewer.pose import load_movement, rasterize
from engines.motion.animation import viewer_core

MAX_DIAGNOSTIC_PARTS = 2048


def inspect_pose(path: Path, root: Path, armature: str, motion: str, frame: int) -> dict:
    if not (0 <= frame <= 100_000):
        raise ValueError('フレーム番号は0～100000で指定してください。')
    model, movement = load_movement(path, root, armature, motion)
    actual = min(frame, movement.duration - 1)
    draws = viewer_core.armature_bone_draws(model, movement, [actual])[actual]
    parts = viewer_core.compose_pose(model, movement, actual, bone_draws=draws)
    if len(parts) > MAX_DIAGNOSTIC_PARTS:
        raise ValueError('表示パーツ数の上限を超えました。')
    bones = []
    for bone in model.bones:
        bones.append({'name': bone.name, 'parent': bone.parent,
                      'z': round(bone.z, 5), 'displays': [
                          {'name': display.name, 'type': display.kind}
                          for display in bone.displays[:32]]})
    sprites = []
    for part in parts:
        x, y = viewer_core.matrix_apply(part.matrix, 0, 0)
        sprites.append({'bone': part.bone_name, 'image': part.image_name,
                        'has_image': part.image is not None,
                        'world_x': round(x, 4), 'world_y': round(y, 4),
                        'z': round(part.z, 5), 'blend': list(part.blend),
                        'color': list(part.tint),
                        'pivot': [part.texture.pivot_x, part.texture.pivot_y],
                        'dimensions': list(viewer_core.sprite_size(part))})
    return {'armature': model.name, 'motion': movement.name,
            'duration': movement.duration, 'loop': movement.loop,
            'frame': actual, 'bones': bones, 'sprites': sprites,
            'missing_images': [part['image'] for part in sprites if not part['has_image']],
            'warnings': model.warnings[:120],
            'loaded_atlases': [p.name for p in model.loaded_plists],
            'particle_emitters': [p.name for p in model.loaded_particle_plists],
            'alignment': viewer_core.alignment_diagnostics(model, movement, actual, parts=parts)[:12000]}


def render_pose(path: Path, root: Path, armature: str, motion: str, frame: int,
                *, bounds: bool = False, flip_uv_x: bool = False,
                flip_uv_y: bool = False, flip_screen_y: bool = False,
                hair_layer: str = 'original', hidden_names: str = '') -> bytes:
    """Safe diagnostic frame: pixel transforms unchanged in the source model."""
    if hair_layer not in ('original', 'swap', 'front', 'back'):
        raise ValueError('不明なレイヤー表示設定です。')
    model, movement = load_movement(path, root, armature, motion)
    if not isinstance(frame, int) or frame < 0 or frame >= movement.duration:
        raise ValueError('Motion範囲内のフレームを指定してください。')
    hidden = set(hidden_names.split(',')) - {''} if hidden_names else set()
    bone_names = {item.name for item in model.bones}
    if not hidden.issubset(bone_names) or len(hidden) > 64:
        raise ValueError('表示切替の対象Boneを確認してください。')
    image = rasterize(
        model, movement, frame, bounds=bounds, hidden=frozenset(hidden),
        flip_uv_x=flip_uv_x, flip_uv_y=flip_uv_y, flip_screen_y=flip_screen_y, hair_layer=hair_layer,
    )
    from .raster_bridge import encode_png
    return encode_png(image)
