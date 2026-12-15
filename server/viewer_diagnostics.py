"""Read-only per-frame Cocos 1.x pose and bone/sprite diagnostics.

The SceneLogic pose adapter is reused without modifying source animations.
Responses contain no filesystem absolute paths.
"""
from __future__ import annotations
from pathlib import Path
from . import bridge
from engines.motion.animation import viewer_core

MAX_DIAGNOSTIC_PARTS = 2048


def inspect_pose(path: Path, root: Path, armature: str, motion: str, frame: int) -> dict:
    if not (0 <= frame <= 100_000):
        raise ValueError('フレーム番号は0～100000で指定してください。')
    model = bridge._cached_model(path, root, armature)
    movement = next((item for item in model.movements if item.name == motion), None)
    if movement is None:
        raise ValueError('選択したMotionがありません。')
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
    import io
    if hair_layer not in ('original', 'swap', 'front', 'back'):
        raise ValueError('不明なレイヤー表示設定です。')
    model = bridge._cached_model(path, root, armature)
    movement = next((item for item in model.movements if item.name == motion), None)
    if movement is None:
        raise ValueError('選択したMotionがありません。')
    if not isinstance(frame, int) or frame < 0 or frame >= movement.duration:
        raise ValueError('Motion範囲内のフレームを指定してください。')
    hidden = set(hidden_names.split(',')) - {''} if hidden_names else set()
    bone_names = {item.name for item in model.bones}
    if not hidden.issubset(bone_names) or len(hidden) > 64:
        raise ValueError('表示切替の対象Boneを確認してください。')
    from . import gpu_preview
    draws = viewer_core.armature_bone_draws(model, movement, [frame])[frame]
    pose=viewer_core.compose_pose(model,movement,frame,hidden=frozenset(hidden),hair_layer=hair_layer,bone_draws=draws)
    image=gpu_preview.render(pose,620,520,
        lambda part,w,h: viewer_core.sprite_pixel_to_screen(part,w,h,1.0,(0,0),
            flip_uv_x=flip_uv_x,flip_uv_y=flip_uv_y,flip_screen_y=flip_screen_y))
    # Overlays are drawn from the same pose without editing the asset model.
    # The CPU diagnostic path paints Bone labels on the source-independent copy.
    if image is None or bounds:
        image, _ = viewer_core.render_armature(
            model, movement, frame, 620, 520, 1.0, (0, 0),
            show_bounds=bounds, hidden=frozenset(hidden),
            flip_uv_x=flip_uv_x, flip_uv_y=flip_uv_y,
            flip_screen_y=flip_screen_y, hair_layer=hair_layer, bone_draws=draws,
        )
    with io.BytesIO() as sink:
        image.save(sink, format='PNG')
        return sink.getvalue()
