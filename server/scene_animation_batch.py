"""Bounded asynchronous animation sprite-sheet cache for Scene Studio.

Lossless, native-resolution PNG sheets pack up to 12 consecutive frames.
Oversized batches are split into multiple sheets instead of shrinking frames.
Render workers run separately
from the pywebview request lock; the UI can continue editing while frames bake.
Never trust paths from the cache key: resolve through scene_render._asset_path.
"""
from __future__ import annotations

import base64
import io
import math
import hashlib
import json
import os
import tempfile
from collections import OrderedDict
from concurrent.futures import ThreadPoolExecutor, Future
from pathlib import Path
from threading import RLock

from PIL import Image

from . import scene_logic
from .bridge import same_animation_revision
from .scene_render import (_asset_path, animation_raster_frames, prepare_animation_raster,
                           render_animation_raster, animation_source_signature)

BATCH_FRAMES = 12
MAX_SHEET_SIDE = 8192
MAX_SHEETS = 12
MAX_PENDING = 3
MAX_CACHE_BYTES = 192 * 1024 * 1024
# Persistent, bounded cache: same source + same motion + same native pixels.
# Version is bumped whenever raster semantics or the sheet layout change.
CACHE_FORMAT_VERSION = 10
MAX_DISK_CACHE_BYTES = 512 * 1024 * 1024
MAX_DISK_ENTRY_BYTES = 96 * 1024 * 1024
_MAX_SHEET_PIXELS = 16_777_216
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
    source, signature, motion, start, count = key
    file = Path(source)
    dependencies = {}
    source_digest = None
    for name, modified, digest in signature:
        path = Path(name)
        if modified == -1:
            raise ValueError("Missing animation cache dependency")
        if path == file:
            source_digest = digest
        elif digest is not None:
            relative = Path(os.path.relpath(path, file.parent)).as_posix()
            dependencies[relative] = digest
    if source_digest is None:
        raise ValueError("Missing animation source digest")
    parameters = json.dumps([motion, start, count], ensure_ascii=False, separators=(',', ':'))
    preimage = scene_logic.call('pose-cache-preimage', {
        'version': CACHE_FORMAT_VERSION, 'source': source_digest,
        'dependencies': dependencies, 'parameters': parameters,
    })
    digest = hashlib.sha256(bytes.fromhex(preimage)).hexdigest()
    return _cache_directory() / (digest + '.json')


def _disk_read(key: tuple, path: Path | None = None) -> dict | None:
    try:
        if path is None:
            path = _disk_path(key)
        if path.stat().st_size > MAX_DISK_ENTRY_BYTES:
            return None
        data = json.loads(path.read_bytes())
        if not isinstance(data, dict) or data.get('start') != key[-2] or data.get('count') != key[-1]:
            return None
        pages = data.get('pages', [data])
        if not isinstance(pages, list) or not pages or len(pages) > BATCH_FRAMES:
            return None
        if not all(isinstance(p, dict) and isinstance(p.get('image'), str) and
                   p['image'].startswith('data:image/png;base64,') and
                   len(p['image']) < MAX_DISK_ENTRY_BYTES for p in pages):
            return None
        os.utime(path, None)  # LRU by access time, without a database.
        return data
    except (OSError, ValueError, TypeError, UnicodeError):
        return None


def _disk_write(path: Path, sheet: dict) -> None:
    # Cache errors must never prevent the original animation from rendering.
    temporary: Path | None = None
    try:
        raw = json.dumps(sheet, ensure_ascii=False, separators=(',', ':')).encode('utf-8')
        if len(raw) > MAX_DISK_ENTRY_BYTES:
            return
        directory = _cache_directory()
        directory.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=directory, prefix='.writing_', suffix='.tmp', delete=False) as stream:
            temporary = Path(stream.name)
            stream.write(raw)
        os.replace(temporary, path)
        temporary = None
        files = sorted(((p.stat().st_mtime_ns, p, p.stat().st_size)
                        for p in directory.glob('*.json') if p.is_file()), reverse=True)
        total = sum(size for _, _, size in files)
        for _, file, size in reversed(files):
            if total <= MAX_DISK_CACHE_BYTES:
                break
            try:
                file.unlink()
                total -= size
            except OSError:
                pass
    except (OSError, TypeError, ValueError):
        pass
    finally:
        if temporary is not None:
            try:
                temporary.unlink(missing_ok=True)
            except OSError:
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
        size = sum(len(page['image']) for page in ready['pages']) if 'pages' in ready else len(ready['image'])
        while _READY and (len(_READY) >= MAX_SHEETS or _READY_BYTES + size > MAX_CACHE_BYTES):
            _, old = _READY.popitem(last=False)
            _READY_BYTES -= sum(len(page['image']) for page in old['pages']) if 'pages' in old else len(old['image'])
        if size <= MAX_CACHE_BYTES:
            _READY[key] = ready
            _READY_BYTES += size


def _page_layout(width: int, height: int, remaining: int) -> tuple[int, int]:
    """Return (frames on page, columns) without changing source resolution."""
    if width <= 0 or height <= 0 or width > MAX_SHEET_SIDE or height > MAX_SHEET_SIDE:
        raise ValueError('アニメーションの実寸画像がシート上限を超えています。')
    pixels = width * height
    if pixels > _MAX_SHEET_PIXELS:
        raise ValueError('アニメーションの実寸画像がシート画素数の上限を超えています。')
    columns = min(4, remaining, MAX_SHEET_SIDE // width)
    capacity = min(remaining, _MAX_SHEET_PIXELS // pixels, columns * (MAX_SHEET_SIDE // height))
    # Fill complete rows when possible to avoid padding large empty tiles.
    count = max(1, capacity)
    columns = min(columns, count)
    return count, columns


def _encode_page(cells: list[Image.Image], width: int, height: int,
                 start: int, columns: int) -> dict:
    rows = math.ceil(len(cells) / columns)
    page = Image.new('RGBA', (width * columns, height * rows))
    try:
        for index, cell in enumerate(cells):
            page.paste(cell, ((index % columns) * width, (index // columns) * height))
        stream = io.BytesIO()
        page.save(stream, format='PNG', optimize=False, compress_level=1)
        return {'image': 'data:image/png;base64,' + base64.b64encode(stream.getvalue()).decode('ascii'),
                'tile_width': width, 'tile_height': height, 'columns': columns,
                'start': start, 'count': len(cells)}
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
    page_count = columns = 0
    try:
        prepared = prepare_animation_raster(root, entry)
        width, height = prepared['raster_width'], prepared['raster_height']
        world_width, world_height = prepared['width'], prepared['height']
        bounds = list(prepared['bounds'])
        for frame, actual in enumerate(animation_raster_frames(prepared, start, count), start):
            # Avoid PNG encode/base64/decode and source-model lookup per frame.
            cell = render_animation_raster(prepared, actual)
            if cell.mode != 'RGBA' or cell.size != (width, height):
                converted = cell.convert('RGBA')
                cell.close()
                cell = converted
            if cell.size != (width, height):
                cell.close()
                raise ValueError('アニメーションのフレーム寸法が一致しません。')
            if not pending:
                page_count, columns = _page_layout(width, height, start + count - frame)
            pending.append(cell)
            if len(pending) == page_count:
                pages.append(_encode_page(pending, width, height, frame + 1 - page_count, columns))
                for item in pending: item.close()
                pending.clear()
        if pending:
            pages.append(_encode_page(pending, width, height, start + count - len(pending), columns))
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
    global _READY_BYTES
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
