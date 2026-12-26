"""Scene file naming and conflict-aware renaming.

Every saved scene lives in out/scene/<scene>.json. No filesystem path
from scene data is trusted as a destination except the validated scene key.
"""
from __future__ import annotations

from hashlib import sha256 as scene_name_digest
import re
import json
import os
import subprocess
import time
import uuid
from pathlib import Path
from typing import Any

from engines.json_encoding import compact_json_bytes

from . import scene_logic
from .storage import MAX_READ, StorageError, atomic_write, read_bytes, safe_relative, sha256

SCENE_NAME_MAX_LENGTH = 120
SCENE_KEY = re.compile(r"(?:[a-z0-9_]+/)*[a-z][a-z0-9_]*\Z")
SCENE_NAME_FORMAT = f'scene配下の相対パス（拡張子なし、1～{SCENE_NAME_MAX_LENGTH}文字、scene_indexは予約名）'
WINDOWS_RESERVED = re.compile(r"^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)", re.I)
SCENE_FOLDER = 'out/scene'


def valid_scene_name(name: object) -> bool:
    return (isinstance(name, str) and len(name) <= SCENE_NAME_MAX_LENGTH
            and SCENE_KEY.fullmatch(name) is not None
            and name.rsplit('/', 1)[-1] != 'scene_index'
            and not any(WINDOWS_RESERVED.match(part) for part in name.split('/')))


def scene_path(name: object) -> str:
    if not valid_scene_name(name):
        raise StorageError(f'シーン名は{SCENE_NAME_FORMAT}にしてください。')
    return f'{SCENE_FOLDER}/{name}.json'


def _assert_unique_target(folder: Path, target: Path, original: Path) -> None:
    """Check the new name and the resulting saved Scene IDs."""
    names = [target.relative_to(folder).with_suffix('').as_posix()]
    for candidate in sorted(folder.rglob('*.json')):
        if candidate.relative_to(folder).as_posix().casefold() == target.relative_to(folder).as_posix().casefold() and candidate != original:
            raise StorageError('同名のシーンファイルが既に存在します。別のシーン名を指定してください。')
        name = candidate.relative_to(folder).with_suffix('').as_posix()
        if candidate != original and valid_scene_name(name) and candidate.is_file():
            names.append(name)
    try:
        scene_logic.call('validate-scene-ids', [
            (name, list(scene_name_digest(name.encode('utf-8')).digest())) for name in names
        ])
    except ValueError as error:
        raise StorageError(f'シーンIDの検証に失敗しました。 {error}') from error


def save_scene_document(root: Path, original_relative: str, document: dict, *,
                        expected_hash: str | None, overwrite: bool) -> dict:
    target_relative = scene_path(document.get('scene'))
    target = safe_relative(root, target_relative)
    original = safe_relative(root, original_relative)
    if original.parent != target.parent or original.suffix.lower() != '.json':
        raise StorageError('シーンの保存先が不正です。')
    _assert_unique_target(safe_relative(root, SCENE_FOLDER), target, original)
    wire = scene_references(root, 'encode', document)
    validate_output_fields(wire)
    _validate_overlays(root, original, target, wire)
    encoded = compact_json_bytes(wire)
    if original == target:
        return atomic_write(root, target_relative, encoded,
                            expected_hash=expected_hash, overwrite=overwrite)
    source_exists = original.is_file()
    if source_exists:
        if not overwrite or expected_hash is None:
            raise StorageError('保存中のシーンを変更するには元ファイルの確認情報が必要です。')
        if sha256(original.read_bytes()) != expected_hash:
            raise StorageError('元シーンが外部で変更されています。再読込後に保存してください。')
    elif expected_hash is not None:
        raise StorageError('元シーンが見つかりません。再読込してください。')
    # Explicit backup preserves original bytes when the scene is renamed.
    backup = None
    if source_exists:
        stamp = time.strftime('%Y%m%d_%H%M%S')
        for number in range(100):
            candidate = original.with_name(f'{original.name}.{stamp}.{number:02}.bak')
            try:
                with candidate.open('xb') as handle:
                    handle.write(original.read_bytes())
                    handle.flush()
                    os.fsync(handle.fileno())
                backup = candidate
                break
            except FileExistsError:
                continue
        if backup is None:
            raise StorageError('シーン名変更前のバックアップを作成できません。')
    # Case-only renames on Windows need a staging name because the target may
    # compare equal to the source on the filesystem.
    case_only = source_exists and original.name.casefold() == target.name.casefold()
    staging = None
    if case_only:
        staging = original.with_name(f'.scene_rename_{uuid.uuid4().hex}.tmp')
        os.replace(original, staging)
    try:
        if target.exists():
            raise StorageError('同名のシーンファイルが既に存在します。')
        saved = atomic_write(root, target_relative, encoded, overwrite=False)
        try:
            old = staging if staging else original
            if source_exists:
                if sha256(old.read_bytes()) != expected_hash:
                    raise StorageError('元シーンが外部で変更されています。再読込してください。')
                old.unlink()
        except Exception:
            target.unlink(missing_ok=True)
            raise
    except Exception:
        if staging and staging.exists():
            os.replace(staging, original)
        raise
    if backup:
        saved['backup'] = backup.relative_to(root).as_posix()
    saved['renamed_from'] = original_relative if expected_hash is not None else None
    return saved


def scene_references(root: Path, operation: str, document: dict | bytes) -> dict:
    binary = scene_logic.resolve_native_binary(
        'tools-desktop', scene_logic.MANIFEST.parent / 'desktop/Cargo.toml', 'TOOLS_DESKTOP_BINARY',
    )
    process = subprocess.run(
        [str(binary), '--scene-references', operation, str(root.resolve())],
        input=document if isinstance(document, bytes) else compact_json_bytes(document),
        capture_output=True, check=False,
        creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0),
    )
    if process.returncode:
        raise StorageError(process.stderr.decode('utf-8', errors='replace').strip())
    return json.loads(process.stdout)


def validate_output_fields(document: dict) -> None:
    try:
        scene_logic.call('validate-scene-output-fields', document)
    except ValueError as error:
        raise StorageError(str(error)) from error


def _validate_overlays(root: Path, original: Path, target: Path, document: dict) -> None:
    if original != target and original.is_file():
        folder = safe_relative(root, SCENE_FOLDER)
        original_name = original.relative_to(folder).with_suffix('').as_posix()
        for candidate in folder.rglob('*.json'):
            name = candidate.relative_to(folder).with_suffix('').as_posix()
            if candidate == original or not valid_scene_name(name):
                continue
            raw = read_bytes(root, scene_path(name))
            value = json.loads(raw)
            if isinstance(value, dict) and isinstance(value.get('overlays'), list) and original_name in value['overlays']:
                raise StorageError(f'{name} -> {original_name}: rename would leave an unresolved overlay Scene')
    if 'overlays' not in document:
        return
    scenes: dict[str, str] = {}
    seen = {document.get('scene')}
    pending = list(document['overlays']) if isinstance(document['overlays'], list) else []
    while pending:
        name = pending.pop()
        if not valid_scene_name(name) or name in seen:
            continue
        seen.add(name)
        relative = scene_path(name)
        candidate = safe_relative(root, relative)
        if (original != target and candidate == original) or not candidate.is_file():
            continue
        raw = read_bytes(root, relative).decode('utf-8')
        scenes[name] = raw
        try:
            value = json.loads(raw)
        except ValueError:
            continue  # Rust reports the invalid JSON with the reference chain.
        if isinstance(value, dict) and isinstance(value.get('overlays'), list):
            pending.extend(value['overlays'])
    try:
        scene_logic.call('resolve-scene-overlays', {'root': document, 'scenes': scenes})
    except ValueError as error:
        raise StorageError(str(error)) from error


def read_preview_scene(root: Path, name: object) -> dict:
    from .paths import checked_path
    path = scene_path(name)
    checked_path(root, 'scene', path, must_exist=True)
    source = read_bytes(root, path, MAX_READ).removeprefix(b'\xef\xbb\xbf')
    resolved = scene_references(root, 'resolve', source)
    preview = scene_logic.call('preview-scene-document', resolved)
    if preview['data'].get('scene') != name:
        raise ValueError('シーン名とファイル名が一致しません。')
    return preview


def generated_references(value: Any, label: str = '$'):
    """Find material references including nested show events and extension fields."""
    references = scene_logic.call('generated-document-references', compact_json_bytes(value))
    orders = {}
    diagnostics = []
    for pointer, path in references:
        position = value
        location = label
        order = []
        for part in _pointer_parts(pointer):
            if isinstance(position, list):
                index = int(part)
                location += f'[{index}]'
                position = position[index]
            else:
                if id(position) not in orders:
                    orders[id(position)] = {name: index for index, name in enumerate(position)}
                index = orders[id(position)][part]
                location += f'[{json.dumps(part, ensure_ascii=False)}]'
                position = position[part]
            order.append(index)
        diagnostics.append((order, location, path))
    for _, location, path in sorted(diagnostics):
        yield location, path


def _pointer_parts(pointer: str) -> list[str]:
    return [part.replace('~1', '/').replace('~0', '~') for part in pointer.split('/')[1:]]
