"""Build and composite window patches from the validated geometry plan."""
from __future__ import annotations

from PIL import Image

from .. import raster_bridge
from .limits import MAX_IMAGE_SIDE, MAX_OUTPUT_PIXELS


def _render_slice_region(tile: Image.Image, dest_size: tuple[int, int], fill: str,
                         tile_x: bool, tile_y: bool) -> Image.Image:
    width, height = dest_size
    if fill == 'stretch':
        return raster_bridge.resize(tile, (width, height))
    if not tile_x and tile.width != width:
        tile = raster_bridge.resize(tile, (width, tile.height))
    if not tile_y and tile.height != height:
        tile = raster_bridge.resize(tile, (tile.width, height))
    return tile


def _nine_slice(source: Image.Image, record: dict) -> Image.Image:
    from ..scene_windows import window_plan
    dimensions, patches = window_plan(source.size, record, max_side=MAX_IMAGE_SIDE,
                                      max_pixels=MAX_OUTPUT_PIXELS)
    sources = []
    raster_patches = []
    fill = record.get('fill', 'repeat')
    for origin, size, crop, tile_x, tile_y in patches:
        tile = source.crop(tuple(crop))
        dest_size = tuple(size)
        if tile.size != dest_size:
            tile = _render_slice_region(tile, dest_size, fill, tile_x, tile_y)
        raster_patches.append((len(sources), origin, size, (0, 0, tile.width, tile.height), False))
        sources.append(tile)
    return raster_bridge.compose(dimensions, sources, raster_patches)
