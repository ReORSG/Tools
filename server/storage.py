"""Explicit-root file access, conflict checking, atomic writes and backups."""
from __future__ import annotations

import hashlib
from pathlib import Path, PurePosixPath
import time

MAX_READ = 32 * 1024 * 1024
MAX_WRITE = 12 * 1024 * 1024


class StorageError(ValueError):
    pass


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def safe_relative(root: Path, relative: str, *, must_exist: bool = False) -> Path:
    if not isinstance(relative, str) or not relative or "\\" in relative or "\x00" in relative:
        raise StorageError('相対パスを指定してください。')
    rel = PurePosixPath(relative)
    if rel.is_absolute() or any(part in ('..', '.', '') for part in rel.parts) or ':' in rel.parts[0]:
        raise StorageError('素材Rootの外にあるパスは使用できません。')
    if any(part.casefold() == '.git' for part in rel.parts):
        raise StorageError('Git管理領域へのアクセスは許可されません。')
    root = root.resolve(strict=True)
    path = root.joinpath(*rel.parts)
    # No symlinks at any depth, even when the target remains inside root.
    cursor = root
    for part in rel.parts:
        cursor = cursor / part
        if cursor.is_symlink():
            raise StorageError('シンボリックリンクを経由した参照は許可されません。')
    absolute = path.resolve(strict=False)
    if absolute == root or not absolute.is_relative_to(root):
        raise StorageError('素材Rootの外にあるパスは使用できません。')
    if must_exist and not absolute.is_file():
        raise StorageError('指定ファイルが見つかりません。')
    return absolute


def _native(operation: str, root: Path, **parameters):
    from .storage_bridge import invoke
    try:
        return invoke(operation, root, **parameters)
    except (ValueError, OSError) as error:
        raise StorageError(str(error)) from error


def read_bytes(root: Path, relative: str, limit: int = MAX_READ) -> bytes:
    return _native('read', root, path=relative, limit=limit)


def atomic_write(root: Path, relative: str, content: bytes, *,
                 expected_hash: str | None = None, overwrite: bool = False) -> dict:
    return _native('write', root, path=relative, content=content,
                   expected_hash=expected_hash, overwrite=overwrite,
                   stamp=time.strftime('%Y%m%d_%H%M%S'))


def list_files(root: Path, suffixes: frozenset[str], *, limit: int = 1500, depth: int = 7) -> list[dict]:
    return _native('list', root, suffixes=sorted(suffixes), limit=limit, depth=depth)


def replace_recovery(root: Path, relative: str, content: bytes) -> dict:
    """Replace recovery data without creating authoring backups."""
    return _native('replace', root, path=relative, content=content)


def delete_recovery(root: Path, relative: str) -> None:
    _native('delete_recovery', root, path=relative)


def hash_file_at(root: Path, relative: str) -> str:
    return _native('hash', root, path=relative)


def _hash_batch(root: Path, paths: list[str]) -> dict[str, str]:
    values = _native('hash_batch', root, paths=paths)
    if len(values) != len(paths):
        raise StorageError('Tools storage returned incomplete hash data')
    return dict(zip(paths, values))


def hash_files_at(root: Path, relatives: list[str]) -> dict[str, str]:
    from engines.json_encoding import compact_json_bytes
    hashes = {}
    batch = []
    size = 0
    for path in relatives:
        length = len(compact_json_bytes(path)) + 1
        if batch and size + length > 32 * 1024:
            hashes.update(_hash_batch(root, batch))
            batch, size = [], 0
        batch.append(path)
        size += length
    if batch:
        hashes.update(_hash_batch(root, batch))
    return hashes
