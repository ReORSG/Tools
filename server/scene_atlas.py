"""Apply shared atlas geometry with Pillow in the Tools preview host."""
from __future__ import annotations

from functools import lru_cache
from itertools import islice

from . import scene_logic

ATLAS_PLAN_BATCH_SIZE = 4096


@lru_cache(maxsize=512)
def restoration_plan(texture, original, packed_origin, packed_size, trim, rotation):
    return scene_logic.call('atlas-restore', {
        'texture': texture, 'original': original, 'packed_origin': packed_origin,
        'packed_size': packed_size, 'trim': trim, 'rotation': rotation,
    })


def _frame_plan_input(texture, frame):
    return {
        'texture': texture, 'original': (frame.source_width, frame.source_height),
        'packed_origin': (frame.x, frame.y), 'packed_size': (frame.packed_width, frame.packed_height),
        'trim': (frame.trim_x, frame.trim_y), 'rotation': 'cw' if frame.rotated else 'none',
    }


def restoration_plans(texture, frames):
    inputs = (_frame_plan_input(texture, frame) for frame in frames)
    while batch := list(islice(inputs, ATLAS_PLAN_BATCH_SIZE)):
        results = scene_logic.call('atlas-restore-batch', batch)
        if len(results) != len(batch):
            raise ValueError('アトラスの復元計画の件数が一致しません。')
        yield from results


def restore_sprite(image, frame, packed_rotation='cw'):
    from PIL import Image

    if packed_rotation not in ('cw', 'ccw'):
        raise ValueError("packed_rotation は 'cw' または 'ccw' を指定してください")
    rotation = packed_rotation if frame.rotated else 'none'
    cached = getattr(frame, 'restoration', None)
    # The precomputed batch uses clockwise packing for rotated frames.
    if cached is not None and cached[0] == image.size and rotation != 'ccw':
        plan = cached[1]
    else:
        plan = restoration_plan(
            image.size, (frame.source_width, frame.source_height), (frame.x, frame.y),
            (frame.packed_width, frame.packed_height), (frame.trim_x, frame.trim_y), rotation,
        )
    output, crop, origin, quarter_turns = plan
    pixels = image.crop(tuple(crop))
    if quarter_turns:
        transpose = getattr(Image, 'Transpose', Image)
        operation = {1: transpose.ROTATE_90, -1: transpose.ROTATE_270}[quarter_turns]
        pixels = pixels.transpose(operation)
    result = Image.new('RGBA', tuple(output), (0, 0, 0, 0))
    result.paste(pixels, tuple(origin))
    return result
