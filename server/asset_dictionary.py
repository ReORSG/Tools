"""Build local extension dictionaries from ./assets without modifying source assets.

The Rust encoder produces the directory-index dictionary and hashes ambiguous
filenames. Output subfolders are lowercase by convention.
"""
from __future__ import annotations

from engines.json_encoding import compact_json_bytes

from collections import defaultdict
import os
import re
from pathlib import Path
from typing import Any

from . import tools_core
from .storage import MAX_WRITE, StorageError, safe_relative, sha256, atomic_write, hash_file_at, hash_files_at

EXTENSIONS: tuple[str, ...] = (
    '.css', '.exportjson', '.hca', '.html', '.jpg', '.js', '.json',
    '.otf', '.plist', '.png', '.ttc', '.ttf', '.usm',
)
CLIENT_BASENAME = re.compile(r'[A-Za-z0-9_(). -]+\Z')


def validate_asset_path(relative: str) -> None:
    if (not isinstance(relative, str) or any(part in ('', '.', '..') for part in relative.split('/'))
            or any(ord(c) < 32 or ord(c) == 127 or c in '\\:?#%' for c in relative)
            or relative.split('/')[0].lower() in ('.versions', 'assets')
            or relative.lower() == 'dict/active.json'
            or relative.lower().startswith('dict/generations/')):
        raise ValueError(f'素材Pathが不正または予約領域です: {relative!r}')


OUTPUT_NAME = 'assets_dict.json'
OUTPUT_ROOT = 'out/dict'
MAX_FILES = 250_000


def hash_file(path: Path, *, stable: bool = False) -> str:
    return hash_file_at(path.parent, path.name)


def collect(root: Path) -> tuple[dict[str, dict[str, dict[str, Any]]], dict[str, Any]]:
    """Return the directory-index dictionary and a compact summary."""
    assets = safe_relative(root, 'assets/.scan_marker').parent
    output = safe_relative(root, f'{OUTPUT_ROOT}/.output_marker').parent
    grouped: dict[str, dict[str, list[Path]]] = {ext: defaultdict(list) for ext in EXTENSIONS}
    scanned = 0
    path_keys = set()
    name_counts = defaultdict(int)
    spellings: dict[str, str] = {}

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
            path_key = (relative.rpartition('/')[0], key)
            if path_key in path_keys:
                raise ValueError(f'辞書の保存先パスが衝突しています: {relative}')
            spelling = spellings.setdefault(key, name)
            if spelling != name:
                raise ValueError(f'素材辞書の元ファイル名が衝突しています: {spelling}, {name}')
            path_keys.add(path_key)
            name_counts[key] += 1
            scanned += 1
            if scanned > MAX_FILES:
                raise StorageError(f'アセットが多すぎます（上限 {MAX_FILES:,} ファイル）。')
            grouped[ext][name].append(path)

    duplicate_paths = [path.relative_to(assets).as_posix()
                       for group in grouped.values() for name, paths in group.items() if name_counts[name.lower()] > 1
                       for path in paths]
    hashes = hash_files_at(assets, duplicate_paths)
    # Keep each extension within the existing Rust bridge request size limit.
    # The core also supplies empty dictionary records and their statistics.
    dictionaries = {}
    stats = []
    empty = None
    for ext, group in grouped.items():
        relatives = [path.relative_to(assets).as_posix()
                     for paths in group.values() for path in paths]
        if relatives:
            result = tools_core.call('resource.dictionary_compact', {
                'files': [[relative, hashes.get(relative)] for relative in relatives]})
        else:
            if empty is None:
                empty = tools_core.call('resource.dictionary_compact', {'files': []})
            result = empty
        dictionaries[ext] = result['outputs'][f'{OUTPUT_ROOT}/{ext[1:]}/{OUTPUT_NAME}']
        stats.append(next(row for row in result['summary']['extensions'] if row['extension'] == ext))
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
