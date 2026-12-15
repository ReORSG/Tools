"""Apply shared atlas geometry with Pillow in the Tools preview host."""
from __future__ import annotations

from functools import lru_cache

from . import scene_logic


@lru_cache(maxsize=512)
def restoration_plan(texture, original, packed_origin, packed_size, trim, rotation):
    return scene_logic.call('atlas-restore', {
        'texture': texture, 'original': original, 'packed_origin': packed_origin,
        'packed_size': packed_size, 'trim': trim, 'rotation': rotation,
    })


def restore_sprite(image, frame):
    from PIL import Image

    rotation = 'cw' if frame.rotated else 'none'
    output, crop, origin = restoration_plan(
        image.size, (frame.source_width, frame.source_height), (frame.x, frame.y),
        (frame.packed_width, frame.packed_height), (frame.trim_x, frame.trim_y), rotation,
    )
    pixels = image.crop(tuple(crop))
    if frame.rotated:
        pixels = pixels.transpose(getattr(Image, 'Transpose', Image).ROTATE_90)
    result = Image.new('RGBA', tuple(output), (0, 0, 0, 0))
    result.paste(pixels, tuple(origin))
    return result
