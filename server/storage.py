"""Explicit-root file access, conflict checking, atomic writes and backups."""
from __future__ import annotations

import hashlib
import os
from pathlib import Path, PurePosixPath
import tempfile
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


def read_bytes(root: Path, relative: str, limit: int = MAX_READ) -> bytes:
    path = safe_relative(root, relative, must_exist=True)
    if path.stat().st_size > limit:
        raise StorageError('ファイルが読み込み上限を超えています。')
    with path.open('rb') as f:
        content = f.read(limit + 1)
    if len(content) > limit:
        raise StorageError('ファイルが読み込み上限を超えています。')
    return content


def atomic_write(root: Path, relative: str, content: bytes, *,
                 expected_hash: str | None = None, overwrite: bool = False) -> dict:
    if len(content) > MAX_WRITE:
        raise StorageError('保存内容のサイズが上限を超えています。')
    target = safe_relative(root, relative)
    target.parent.mkdir(parents=True, exist_ok=True)
    old = target.read_bytes() if target.is_file() else None
    if old is not None:
        if not overwrite:
            raise StorageError('既存ファイルがあります。上書き確認が必要です。')
        if expected_hash is None or sha256(old) != expected_hash:
            raise StorageError('外部で変更されたファイルです。再読込後に保存してください。')
    else:
        if expected_hash is not None:
            raise StorageError('元ファイルが見つかりません。保存先を確認してください。')
    backup_path = None
    # Backups are separate new files, never overwrite an existing backup.
    if old is not None:
        stamp = time.strftime('%Y%m%d_%H%M%S')
        for number in range(100):
            name = f'{target.name}.{stamp}.{number:02}.bak'
            candidate = target.with_name(name)
            try:
                with candidate.open('xb') as backup:
                    backup.write(old)
                    backup.flush()
                    os.fsync(backup.fileno())
                backup_path = candidate
                break
            except FileExistsError:
                continue
        if backup_path is None:
            raise StorageError('バックアップの保存先を確保できませんでした。')
    temporary = None
    try:
        with tempfile.NamedTemporaryFile('wb', dir=target.parent, prefix='.' + target.name + '.',
                                         suffix='.tmp', delete=False) as handle:
            temporary = Path(handle.name)
            handle.write(content)
            handle.flush()
            os.fsync(handle.fileno())
        if sha256(temporary.read_bytes()) != sha256(content):
            raise StorageError('保存直前の整合性確認に失敗しました。')
        os.replace(temporary, target)
        temporary = None
        if os.name != 'nt':
            fd = os.open(target.parent, os.O_RDONLY)
            try: os.fsync(fd)
            finally: os.close(fd)
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)
    return {'path': relative, 'sha256': sha256(content),
            'backup': backup_path.relative_to(root).as_posix() if backup_path else None}


def list_files(root: Path, suffixes: frozenset[str], *, limit: int = 1500, depth: int = 7) -> list[dict]:
    result = []
    root = root.resolve(strict=True)
    def visit(folder: Path, level: int) -> None:
        if level > depth or len(result) >= limit:
            return
        try:
            entries = sorted(folder.iterdir(), key=lambda p: (not p.is_dir(), p.name.lower()))
        except (PermissionError, OSError):
            return
        for path in entries:
            if len(result) >= limit: return
            if path.name.startswith('.') or path.is_symlink(): continue
            if path.is_dir():
                if path.name.casefold() in {'node_modules','__pycache__','.git','venv','build','dist','scene_generated','.scene_generated'}: continue
                visit(path, level+1)
            elif path.suffix.lower() in suffixes and path.is_file():
                try: size=path.stat().st_size
                except OSError: continue
                if size <= MAX_READ:
                    result.append({'path': path.relative_to(root).as_posix(), 'size': size})
    visit(root,0)
    return result
