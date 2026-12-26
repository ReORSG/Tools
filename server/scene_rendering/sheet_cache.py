"""Persistent animation pages. The batch scheduler owns in-memory requests."""
from __future__ import annotations

import hashlib
import json
import os
import stat
import tempfile
from pathlib import Path

from .. import scene_logic


def filename(key: tuple, version: int) -> str:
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
    preimage = scene_logic.call('pose-cache-preimage', {
        'version': version, 'source': source_digest,
        'dependencies': dependencies, 'parameters': [motion, start, count],
    })
    return hashlib.sha256(bytes.fromhex(preimage)).hexdigest() + '.json'


def read(path: Path, key: tuple, *, entry_limit: int, max_frames: int) -> dict | None:
    if path.stat().st_size > entry_limit:
        return None
    data = json.loads(path.read_bytes())
    if not isinstance(data, dict) or data.get('start') != key[-2] or data.get('count') != key[-1]:
        return None
    pages = data.get('pages', [data])
    if not isinstance(pages, list) or not pages or len(pages) > max_frames:
        return None
    if not all(isinstance(p, dict) and isinstance(p.get('image'), str) and
               p['image'].startswith('data:image/png;base64,') and
               len(p['image']) < entry_limit for p in pages):
        return None
    os.utime(path, None)  # LRU by access time, without a database.
    return data


def _evict(directory: Path, limit: int) -> None:
    files = []
    for path in directory.glob('*.json'):
        try:
            info = path.stat()
        except (FileNotFoundError, NotADirectoryError):
            continue
        if stat.S_ISREG(info.st_mode):
            files.append((info.st_mtime_ns, path, info.st_size))

    # Match the old path tie-breaker on filesystems with coarse timestamps.
    total = sum(size for _, _, size in files)
    if total <= limit:
        return
    files.sort()
    for _, path, size in files:
        try:
            path.unlink()
        except OSError:
            continue
        total -= size
        if total <= limit:
            break


def write(directory: Path, path: Path, sheet: dict, *, entry_limit: int, cache_limit: int) -> None:
    temporary: Path | None = None
    try:
        raw = json.dumps(sheet, ensure_ascii=False, separators=(',', ':')).encode('utf-8')
        if len(raw) > entry_limit:
            return
        directory.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=directory, prefix='.writing_', suffix='.tmp', delete=False) as stream:
            temporary = Path(stream.name)
            stream.write(raw)
        os.replace(temporary, path)
        temporary = None
        _evict(directory, cache_limit)
    finally:
        if temporary is not None:
            try:
                temporary.unlink(missing_ok=True)
            except OSError:
                pass
