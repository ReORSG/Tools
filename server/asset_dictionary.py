"""Build local extension dictionaries from ./assets without modifying source assets.

The grouping/hash rules are ported from the user-provided collect_by_extension.py:
case-insensitive extension matching, plain path for unique names, and SHA-256
buckets for duplicate names. Output subfolders are lowercase by convention.
"""
from __future__ import annotations

from engines.json_encoding import compact_json_bytes

from collections import defaultdict
import hashlib
import os
import re
from pathlib import Path
from typing import Any

from . import tools_core
from .storage import MAX_WRITE, StorageError, safe_relative, sha256, atomic_write

EXTENSIONS: tuple[str, ...] = (
    '.css', '.exportjson', '.hca', '.html', '.jpg', '.js', '.json',
    '.plist', '.png', '.usm',
)
CLIENT_BASENAME = re.compile(r'[A-Za-z0-9_(). -]+\Z')


def validate_asset_path(relative: str) -> None:
    if (not isinstance(relative, str) or any(part in ('', '.', '..') for part in relative.split('/'))
            or any(ord(c) < 32 or ord(c) == 127 or c in '\\:' for c in relative)
            or relative.split('/')[0].lower() in ('.versions', 'assets')
            or relative.lower() == 'dict/active.json'
            or relative.lower().startswith('dict/generations/')):
        raise ValueError(f'素材Pathが不正または予約領域です: {relative!r}')


OUTPUT_NAME = 'assets_dict.json'
OUTPUT_ROOT = 'out/dict'
READ_CHUNK = 1024 * 1024
MAX_FILES = 250_000


def _file_revision(stat: os.stat_result) -> tuple[int, ...]:
    return stat.st_dev, stat.st_ino, stat.st_size, stat.st_mtime_ns, stat.st_ctime_ns


def hash_file(path: Path, *, stable: bool = False) -> str:
    digest = hashlib.sha256()
    with path.open('rb') as source:
        if stable:
            revision = _file_revision(os.fstat(source.fileno()))
        for block in iter(lambda: source.read(READ_CHUNK), b''):
            digest.update(block)
        if stable and (revision != _file_revision(os.fstat(source.fileno()))
                       or revision != _file_revision(path.stat())):
            raise ValueError(f'ハッシュ計算中に素材が変更されました: {path.name}')
    return digest.hexdigest()


def collect(root: Path) -> tuple[dict[str, dict[str, dict[str, Any]]], dict[str, Any]]:
    """Return the original dictionary record structure and a compact summary."""
    assets = safe_relative(root, 'assets/.scan_marker').parent
    output = safe_relative(root, f'{OUTPUT_ROOT}/.output_marker').parent
    grouped: dict[str, dict[str, list[Path]]] = {ext: defaultdict(list) for ext in EXTENSIONS}
    scanned = 0
    original_names = {}

    def walk_error(error: OSError) -> None:
        raise StorageError(f'アセットを読み取れません: {error}')

    from .paths import is_generated_path
    for current, dirs, names in os.walk(assets, topdown=True, followlinks=False, onerror=walk_error):
        directory = Path(current)
        # Prevent symlink traversal, including linked directories inside assets.
        dirs[:] = sorted(name for name in dirs
                         if not (directory / name).is_symlink()
                         and not is_generated_path(name)
                         and (directory / name).resolve() != output)
        for name in sorted(names):
            path = directory / name
            if path.is_symlink() or not path.is_file():
                continue
            ext = path.suffix.lower()
            if ext not in grouped:
                continue
            relative = path.relative_to(assets).as_posix()
            validate_asset_path(relative)
            if not CLIENT_BASENAME.fullmatch(path.stem):
                raise ValueError(f'辞書の元ファイル名が不正です: {relative}')
            key = name.lower()  # ASCII names only after validation.
            previous = original_names.setdefault(key, relative)
            if previous.rsplit('/', 1)[-1] != name:
                raise ValueError(f'辞書の元ファイル名が大小文字で衝突しています: {previous} / {relative}')
            scanned += 1
            if scanned > MAX_FILES:
                raise StorageError(f'アセットが多すぎます（上限 {MAX_FILES:,} ファイル）。')
            grouped[ext][name].append(path)

    dictionaries: dict[str, dict[str, dict[str, Any]]] = {}
    stats: list[dict[str, Any]] = []
    for ext in EXTENSIONS:
        # Hash only duplicate names, as required by the existing dictionary format.
        # The Rust core owns the record grouping and hash buckets.
        entries = []
        for paths in grouped[ext].values():
            for path in paths:
                entries.append([path.relative_to(assets).as_posix(),
                                hash_file(path) if len(paths) > 1 else None])
        relative = f'{OUTPUT_ROOT}/{ext[1:]}/{OUTPUT_NAME}'
        if entries:
            result = tools_core.call('resource.dictionary_compact', {'files': entries})
            dictionaries[ext] = result['outputs'][relative]
            stats.append(next(row for row in result['summary']['extensions'] if row['extension'] == ext))
        else:
            dictionaries[ext] = {}
            stats.append({'extension': ext, 'files': 0, 'names': 0, 'duplicates': 0,
                          'relative_path': relative})
    return dictionaries, {'files': scanned, 'extensions': stats}


def compile_outputs(root: Path) -> tuple[dict[str, bytes], dict[str, Any]]:
    dictionaries, summary = collect(root)
    outputs = {}
    for ext, records in dictionaries.items():
        relative = f'{OUTPUT_ROOT}/{ext[1:]}/{OUTPUT_NAME}'
        content = compact_json_bytes(records)
        if len(content) > MAX_WRITE:
            raise StorageError(f'{relative}: 出力がサイズ上限を超えています。')
        outputs[relative] = content
    return outputs, summary


def preview(root: Path) -> dict[str, Any]:
    outputs, summary = compile_outputs(root)
    existing: dict[str, str | None] = {}
    changed: list[str] = []
    for relative, content in outputs.items():
        dest = safe_relative(root, relative)
        current = dest.read_bytes() if dest.is_file() else None
        existing[relative] = sha256(current) if current is not None else None
        if current != content:
            changed.append(relative)
    return {**summary, 'expected_sha256': existing, 'changes': changed}


def generate(root: Path, expected: dict[str, str | None]) -> dict[str, Any]:
    """Replace only generated dictionaries after checking the scan preview.

    The caller must explicitly confirm replacement, then supply preview hashes.
    Input files are never opened for writing. Each output uses atomic replace.
    """
    outputs, summary = compile_outputs(root)
    if set(expected) != set(outputs):
        raise StorageError('更新対象が変わりました。もう一度一覧を更新してください。')
    # Preflight all output destinations before changing any file.
    for relative, content in outputs.items():
        dest = safe_relative(root, relative)
        old = dest.read_bytes() if dest.is_file() else None
        old_hash = sha256(old) if old is not None else None
        if old_hash != expected[relative]:
            raise StorageError(f'{relative}: 内容が変更されました。再確認してください。')
        if dest.exists() and not dest.is_file():
            raise StorageError(f'{relative}: 保存先がファイルではありません。')

    written = []
    skipped = []
    for relative, content in outputs.items():
        if sha256(content) == expected[relative]:
            skipped.append(relative)
            continue
        result = atomic_write(root, relative, content, expected_hash=expected[relative],
                              overwrite=expected[relative] is not None)
        written.append(result)
    return {**summary, 'written': written, 'unchanged': skipped}
