"""Bounded asynchronous animation sprite-sheet cache for Scene Studio.

Lossless, native-resolution PNG sheets pack up to 12 consecutive frames.
Oversized batches are split into multiple sheets instead of shrinking frames.
Render workers run separately
from the pywebview request lock; the UI can continue editing while frames bake.
Never trust paths from the cache key: resolve through scene_render._asset_path.
"""
from __future__ import annotations

import base64
import os
from collections import OrderedDict
from concurrent.futures import ThreadPoolExecutor, Future
from pathlib import Path
from threading import RLock

from PIL import Image

from . import scene_logic
from .bridge import same_animation_revision
from .scene_rendering import sheet_cache
from .scene_render import (_asset_path, animation_raster_frames, prepare_animation_raster,
                           render_animation_raster, animation_source_signature)

BATCH_FRAMES = 12
MAX_SHEETS = 12
MAX_PENDING = 3
MAX_CACHE_BYTES = 192 * 1024 * 1024
# Persistent, bounded cache: same source + same motion + same native pixels.
# Version is bumped whenever raster semantics or the sheet layout change.
CACHE_FORMAT_VERSION = 15
MAX_DISK_CACHE_BYTES = 512 * 1024 * 1024
MAX_DISK_ENTRY_BYTES = 96 * 1024 * 1024
_EXECUTOR = ThreadPoolExecutor(max_workers=2, thread_name_prefix='scene_animation_cache')
_LOCK = RLock()
_PENDING: dict[tuple, Future] = {}
_READY: OrderedDict[tuple, dict] = OrderedDict()
_READY_BYTES = 0
_FAILED: OrderedDict[tuple, str] = OrderedDict()


def _cache_directory() -> Path:
    base = os.environ.get('LOCALAPPDATA') or os.environ.get('XDG_CACHE_HOME')
    return (Path(base) if base else Path.home() / '.cache') / 'development_tool_suite' / 'animation_sheets_v2'


def _disk_path(key: tuple) -> Path:
    filename = sheet_cache.filename(key, CACHE_FORMAT_VERSION)
    return _cache_directory() / filename


def _disk_read(key: tuple, path: Path | None = None) -> dict | None:
    try:
        return sheet_cache.read(
            _disk_path(key) if path is None else path, key,
            entry_limit=MAX_DISK_ENTRY_BYTES, max_frames=BATCH_FRAMES,
        )
    except (OSError, ValueError, TypeError, UnicodeError):
        return None


def _disk_write(path: Path, sheet: dict) -> None:
    # Disk cache errors must not prevent rendering an already prepared sheet.
    try:
        sheet_cache.write(
            _cache_directory(), path, sheet,
            entry_limit=MAX_DISK_ENTRY_BYTES, cache_limit=MAX_DISK_CACHE_BYTES,
        )
    except (OSError, TypeError, ValueError):
        pass


def _load_or_raster(root: Path, entry: dict, start: int, count: int, key: tuple) -> dict | None:
    try:
        cache_path = _disk_path(key)
    except (OSError, ValueError):
        cache_path = None
    cached = _disk_read(key, cache_path) if cache_path is not None else None
    sheet = cached if cached is not None else _raster_sheet(root, entry, start, count)
    try:
        current = animation_source_signature(root, Path(key[0]))
        if not same_animation_revision(key[1], current):
            return None
    except (OSError, ValueError):
        return None
    if cache_path is not None and cached is None:
        _disk_write(cache_path, sheet)
    return sheet


def _image_bytes(sheet: dict) -> int:
    # Base64 data URIs are ASCII, so their character count is their byte length.
    if 'pages' not in sheet:
        return len(sheet['image'])
    return sum(len(page['image']) for page in sheet['pages'])


def _collect_finished() -> None:
    global _READY_BYTES
    for key, future in list(_PENDING.items()):
        if not future.done():
            continue
        del _PENDING[key]
        try:
            ready = future.result()
        except Exception as exc:
            _FAILED[key] = str(exc)[:300]
            if len(_FAILED) > MAX_SHEETS:
                _FAILED.popitem(last=False)
            continue
        if ready is None:
            continue
        size = _image_bytes(ready)
        while _READY and (len(_READY) >= MAX_SHEETS or _READY_BYTES + size > MAX_CACHE_BYTES):
            _, old = _READY.popitem(last=False)
            _READY_BYTES -= _image_bytes(old)
        if size <= MAX_CACHE_BYTES:
            _READY[key] = ready
            _READY_BYTES += size


def _sheet_plan(width: int, height: int, start: int, count: int) -> list[dict]:
    return scene_logic.call('animation-sheet-plan', {
        'width': width, 'height': height, 'start': start, 'count': count,
    })


def _page_layout(width: int, height: int, remaining: int) -> tuple[int, int]:
    """Return (frames on page, columns) without changing source resolution."""
    first = _sheet_plan(width, height, 0, remaining)[0]
    return first['count'], first['columns']


def _encode_page(cells: list[Image.Image], width: int, height: int, layout: dict) -> dict:
    from . import raster_bridge
    page = raster_bridge.compose(layout['size'], cells, [
        (role, offset, cell.size, (0, 0, cell.width, cell.height), False)
        for role, (cell, offset) in enumerate(zip(cells, layout['offsets']))
    ])
    try:
        png = raster_bridge.encode_png(page)
        return {'image': 'data:image/png;base64,' + base64.b64encode(png).decode('ascii'),
                'tile_width': width, 'tile_height': height, 'columns': layout['columns'],
                'start': layout['start'], 'count': layout['count']}
    finally:
        page.close()


def _raster_sheet(root: Path, entry: dict, start: int, count: int) -> dict:
    # Use native image resolution, never the 384 px thumbnail from the old
    # performance implementation. Splitting pages costs RAM but preserves UV.
    pages = []
    pending: list[Image.Image] = []
    width = height = 0
    world_width = world_height = 0.0
    bounds = None
    try:
        prepared = prepare_animation_raster(root, entry)
        width, height = prepared['raster_width'], prepared['raster_height']
        world_width, world_height = prepared['width'], prepared['height']
        bounds = list(prepared['bounds'])
        layouts = _sheet_plan(width, height, start, count)
        frames = animation_raster_frames(prepared, start, count)
        if len(frames) != count:
            raise ValueError('アニメーションのフレーム数が一致しません。')
        for layout in layouts:
            offset = layout['start'] - start
            for actual in frames[offset:offset + layout['count']]:
                # Avoid PNG encode/base64/decode and source-model lookup per frame.
                cell = render_animation_raster(prepared, actual)
                if cell.mode != 'RGBA' or cell.size != (width, height):
                    converted = cell.convert('RGBA')
                    cell.close()
                    cell = converted
                if cell.size != (width, height):
                    cell.close()
                    raise ValueError('アニメーションのフレーム寸法が一致しません。')
                pending.append(cell)
            pages.append(_encode_page(pending, width, height, layout))
            for item in pending: item.close()
            pending.clear()
        result = {'width': world_width, 'height': world_height, 'bounds': bounds,
                  'start': start, 'count': count}
        if len(pages) == 1:
            # Preserve the old single-sheet response for existing callers.
            result.update(pages[0])
        else:
            result['pages'] = pages
        return result
    finally:
        for item in pending: item.close()


def animation_sheet(root: Path, entry: object, start: object, count: object) -> dict:
    if not isinstance(entry, dict) or not isinstance(entry.get('key'), str) or not entry['key']:
        raise ValueError('AnimationのMotionが不正です。')
    if type(start) is not int or not 0 <= start <= 50000:
        raise ValueError('開始フレームの範囲が不正です。')
    if type(count) is not int or not 1 <= count <= BATCH_FRAMES or start + count > 50001:
        raise ValueError('連続フレーム数が不正です。')
    file = _asset_path(root, entry.get('file'), suffixes=('.exportjson', '.json'))
    # An unchanged ExportJson can use a newly modified plist/PNG. Do not reuse
    # old sheets (or cached failures) after one of those inputs changes.
    key = (str(file), animation_source_signature(root, file), entry['key'], start, count)
    with _LOCK:
        # Reap completed requests even when their WebView has been closed.
        # Otherwise three abandoned requests would block all future work.
        _collect_finished()
        error = _FAILED.get(key)
        if error is not None:
            raise ValueError(f'連続フレーム生成に失敗しました: {error}')
        hit = _READY.get(key)
        if hit is not None:
            _READY.move_to_end(key)
            return {'pending': False, **hit}
        future = _PENDING.get(key)
        if future is None:
            if len(_PENDING) >= MAX_PENDING:
                return {'pending': True, 'busy': True}
            future = _EXECUTOR.submit(_load_or_raster, root, dict(entry), start, count, key)
            _PENDING[key] = future
        return {'pending': True}


def clear_cache() -> None:
    global _READY_BYTES
    with _LOCK:
        _READY.clear()
        _FAILED.clear()
        _READY_BYTES = 0


def shutdown() -> None:
    _EXECUTOR.shutdown(wait=False, cancel_futures=True)
