"""Resolve the same source movement for inspection, preview and export."""
from __future__ import annotations

from pathlib import Path
from engines.motion.animation import viewer_core
from .. import bridge

FRAME_SIZE = (620, 520)


def load_movement(path: Path, root: Path, armature: str, motion: str):
    model = bridge._cached_model(path, root, armature)
    movement = next((item for item in model.movements if item.name == motion), None)
    if movement is None:
        raise ValueError('選択したMotionがありません。')
    return model, movement


def rasterize(model, movement, frame: int, *, bounds: bool, hidden: frozenset[str],
              flip_uv_x: bool, flip_uv_y: bool, flip_screen_y: bool, hair_layer: str):
    from .. import gpu_preview
    draws = viewer_core.armature_bone_draws(model, movement, [frame])[frame]
    pose = viewer_core.compose_pose(
        model, movement, frame, hidden=hidden, hair_layer=hair_layer, bone_draws=draws,
    )
    image = gpu_preview.render(
        pose, *FRAME_SIZE, flip_uv_x=flip_uv_x, flip_uv_y=flip_uv_y, flip_screen_y=flip_screen_y,
    )
    # Overlays are drawn from the same pose without editing the asset model.
    # The CPU diagnostic path paints Bone labels on the source-independent copy.
    if image is None or bounds:
        image, _ = viewer_core.render_armature(
            model, movement, frame, *FRAME_SIZE, 1.0, (0, 0),
            show_bounds=bounds, hidden=hidden,
            flip_uv_x=flip_uv_x, flip_uv_y=flip_uv_y,
            flip_screen_y=flip_screen_y, hair_layer=hair_layer, bone_draws=draws,
        )
    return image
