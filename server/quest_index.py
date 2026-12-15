"""Quest file ordering and editor-only titles.

Quest IDs are numeric JSON basenames, not fields in authored quest JSON.
The title catalog is outside the game asset directory.  A reorder writes
identical quest bytes under new numeric names; title metadata follows content.
"""
from __future__ import annotations

from engines.json_encoding import compact_json_bytes as _json_bytes
from engines.quest.quest_core import QuestError

import hashlib
import json
import os
import re
import tempfile
import uuid
from datetime import datetime, timezone
from pathlib import Path

from .storage import StorageError, read_bytes, safe_relative

QUEST_FOLDER = 'out/quest'
TITLE_FILE = 'out/.development_tool_suite/quest_titles.json'
BACKUP_FOLDER = 'out/.development_tool_suite/quest_reorder_backups'
QUEST_PATTERN = re.compile(r'(0|[1-9][0-9]*)\.json\Z')
MAX_QUEST_ID = 4_294_967_295
MAX_FILES = 50_000
MAX_FILE_SIZE = 5 * 1024 * 1024
MAX_TITLE_LENGTH = 80
MAX_TITLE_FILE_BYTES = 5 * 1024 * 1024


def _atomic_bytes(target: Path, content: bytes) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    temporary = None
    try:
        with tempfile.NamedTemporaryFile('wb', dir=target.parent, prefix='.' + target.name + '.', suffix='.tmp', delete=False) as f:
            temporary = Path(f.name)
            f.write(content)
            f.flush()
            os.fsync(f.fileno())
        os.replace(temporary, target)
        temporary = None
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def _title_path(root: Path) -> Path:
    return safe_relative(root, TITLE_FILE)


def _titles(root: Path) -> dict[str, str]:
    file = _title_path(root)
    if not file.exists():
        return {}
    if file.stat().st_size > MAX_TITLE_FILE_BYTES:
        raise StorageError('クエスト表示名の保存ファイルが大きすぎます。')
    try:
        doc = json.loads(file.read_text(encoding='utf-8'))
    except (UnicodeError, ValueError) as exc:
        raise StorageError('クエスト表示名ファイルの形式が不正です。') from exc
    if not isinstance(doc, dict) or doc.get('schema_version') != 1 or not isinstance(doc.get('titles'), dict):
        raise StorageError('クエスト表示名ファイルの形式が不正です。')
    result = {}
    for key, title in doc['titles'].items():
        if not isinstance(key, str) or not key.isdecimal() or not isinstance(title, str):
            raise StorageError('クエスト表示名の登録内容が不正です。')
        result[key] = _validate_title(title)
    return result


def _validate_title(value: str) -> str:
    if not isinstance(value, str):
        raise StorageError('表示名には文字列を指定してください。')
    title = value.strip()
    if len(title) > MAX_TITLE_LENGTH or any(ord(char) < 32 or ord(char) == 127 for char in title):
        raise StorageError(f'表示名は改行を含まない{MAX_TITLE_LENGTH}文字以内で指定してください。')
    return title


def _save_titles(root: Path, titles: dict[str, str]) -> None:
    payload = _json_bytes({'schema_version': 1, 'titles': dict(sorted(titles.items(), key=lambda x: int(x[0])))})
    if len(payload) > MAX_TITLE_FILE_BYTES:
        raise StorageError('表示名が保存容量の上限を超えています。')
    _atomic_bytes(_title_path(root), payload)


def _scan(root: Path) -> tuple[list[dict], list[str]]:
    folder = safe_relative(root, QUEST_FOLDER + '/.index_anchor').parent
    if not folder.exists():
        return [], []
    found = []
    skipped = []
    for file in folder.iterdir():
        if file.is_symlink():
            raise StorageError('クエストフォルダーにシンボリックリンクが含まれています。')
        if not file.is_file() or file.suffix.lower() != '.json':
            continue
        matched = QUEST_PATTERN.fullmatch(file.name)
        if not matched or int(matched.group(1)) > MAX_QUEST_ID:
            skipped.append(file.name)
            continue
        if file.stat().st_size > MAX_FILE_SIZE:
            raise StorageError(f'{file.name} が読み込み上限を超えています。')
        found.append({'id': int(matched.group(1)), 'path': f'{QUEST_FOLDER}/{file.name}',
                      'size': file.stat().st_size,
                      'sha256': hashlib.sha256(file.read_bytes()).hexdigest()})
        if len(found) > MAX_FILES:
            raise StorageError('クエストファイルが上限を超えています。')
    found.sort(key=lambda item: item['id'])
    return found, sorted(skipped)


def quest_index(root: Path) -> dict:
    found, skipped = _scan(root)
    names = _titles(root)
    for entry in found:
        entry['title'] = names.get(str(entry['id']), '')
    # The revision protects both files and editor-only titles against external changes.
    fingerprint = _json_bytes({'files': found, 'titles': names})
    revision = hashlib.sha256(fingerprint).hexdigest()
    next_id = (found[-1]['id'] + 1) if found else 1
    if next_id > MAX_QUEST_ID:
        next_id = None
    from . import quest_routes
    route_file = safe_relative(root, quest_routes.ROUTE_PATH)
    # If a dictionary is corrupt, fail closed for reordering, but retain access to Quest editing.
    locked = False
    if route_file.exists():
        try:
            locked = bool(quest_routes.parse(read_bytes(root, quest_routes.ROUTE_PATH, quest_routes.MAX_BYTES)))
        except (ValueError, OSError, QuestError):
            locked = True
    return {'items': found, 'files': found, 'next_id': next_id,
            'revision': revision, 'unmanaged_files': skipped, 'reorder_locked': locked}


def set_quest_title(root: Path, *, quest_id: int, title: str, revision: str) -> dict:
    index = quest_index(root)
    if revision != index['revision']:
        raise StorageError('クエスト一覧が別の操作で変更されました。再読込してください。')
    if type(quest_id) is not int or not any(entry['id'] == quest_id for entry in index['items']):
        raise StorageError('対象のクエストIDが見つかりません。')
    title = _validate_title(title)
    current = _titles(root)
    if title:
        current[str(quest_id)] = title
    else:
        current.pop(str(quest_id), None)
    _save_titles(root, current)
    return quest_index(root)


def reorder_quests(root: Path, *, ordered_paths: list[str], revision: str) -> dict:
    index = quest_index(root)
    entries = index['items']
    originals = [entry['path'] for entry in entries]
    if not isinstance(ordered_paths, list) or len(ordered_paths) != len(originals) or \
            any(not isinstance(path, str) for path in ordered_paths) or \
            len(set(ordered_paths)) != len(ordered_paths) or set(ordered_paths) != set(originals):
        raise StorageError('並べ替え対象のクエスト一覧が一致しません。再読込してください。')
    if revision != index['revision']:
        raise StorageError('クエストファイルが外部で変更されました。再読込してください。')
    if not entries:
        return quest_index(root)
    mappings = {path: f'{QUEST_FOLDER}/{i + 1}.json' for i, path in enumerate(ordered_paths)}
    names = _titles(root)
    new_names = {}
    old_ids = {item['path']: item['id'] for item in entries}
    for i, old in enumerate(ordered_paths, 1):
        title = names.get(str(old_ids[old]), '')
        if title:
            new_names[str(i)] = title
    if all(path == mappings[path] for path in originals) and new_names == names:
        return quest_index(root)
    # Existing explicit bindings must never silently follow renumbered content.
    if index['reorder_locked']:
        raise StorageError('Quest遷移辞書が登録済みまたは確認不能のため、QuestIDの一括再採番はできません。')
    # Prepare durable backups of every source before replacing any quest file.
    identifier = datetime.now(timezone.utc).strftime('%Y%m%d_%H%M%S_') + uuid.uuid4().hex[:10]
    backup_dir = safe_relative(root, f'{BACKUP_FOLDER}/{identifier}/.anchor').parent
    backup_dir.mkdir(parents=True, exist_ok=False)
    source_bytes: dict[str, bytes] = {}
    for entry in entries:
        path = entry['path']
        data = safe_relative(root, path, must_exist=True).read_bytes()
        if hashlib.sha256(data).hexdigest() != entry['sha256']:
            raise StorageError('クエストファイルが外部で変更されました。再読込してください。')
        source_bytes[path] = data
        with (backup_dir / Path(path).name).open('xb') as f:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
    # Drafts are addressed by the old filename; preserve their edit sessions
    # alongside the authored JSON and retarget them by the new numeric ID.
    from .drafts import draft_name
    draft_sources = {}
    draft_targets = {}
    for old in ordered_paths:
        draft_rel = 'out/' + draft_name('quest', old)
        draft_path = safe_relative(root, draft_rel)
        if draft_path.is_file():
            content = draft_path.read_bytes()
            if len(content) > 12 * 1024 * 1024:
                raise StorageError('クエストの復旧データが大きすぎます。')
            try:
                doc = json.loads(content.decode('utf-8'))
            except (UnicodeError, ValueError) as exc:
                raise StorageError('クエストの復旧データが不正です。') from exc
            if not isinstance(doc, dict) or doc.get('tool') != 'quest' or doc.get('source_path') != old:
                raise StorageError('クエストの復旧データの参照先が一致しません。')
            draft_sources[draft_rel] = content
            doc['source_path'] = mappings[old]
            draft_targets['out/' + draft_name('quest', mappings[old])] = _json_bytes(doc)
    for draft_rel, content in draft_sources.items():
        with (backup_dir / Path(draft_rel).name).open('xb') as f:
            f.write(content)
            f.flush()
            os.fsync(f.fileno())
    old_title = _title_path(root)
    old_title_bytes = old_title.read_bytes() if old_title.is_file() else None
    if old_title_bytes is not None:
        with (backup_dir / 'quest_titles.json').open('xb') as f:
            f.write(old_title_bytes)
            f.flush()
            os.fsync(f.fileno())
    target_set = set(mappings.values())
    original_set = set(originals)
    started_writing = False
    try:
        for old in ordered_paths:
            dest = safe_relative(root, mappings[old])
            started_writing = True
            _atomic_bytes(dest, source_bytes[old])
        _save_titles(root, new_names)
        for path, content in draft_targets.items():
            _atomic_bytes(safe_relative(root, path), content)
        for obsolete_draft in set(draft_sources) - set(draft_targets):
            safe_relative(root, obsolete_draft).unlink(missing_ok=True)
        for obsolete in original_set - target_set:
            safe_relative(root, obsolete).unlink()
    except Exception as exc:
        if started_writing:
            try:
                for path, content in source_bytes.items():
                    _atomic_bytes(safe_relative(root, path), content)
                for path in target_set - original_set:
                    safe_relative(root, path).unlink(missing_ok=True)
                for path, content in draft_sources.items():
                    _atomic_bytes(safe_relative(root, path), content)
                for path in set(draft_targets) - set(draft_sources):
                    safe_relative(root, path).unlink(missing_ok=True)
                if old_title_bytes is None:
                    old_title.unlink(missing_ok=True)
                else:
                    _atomic_bytes(old_title, old_title_bytes)
            except OSError:
                raise StorageError(f'保存が中断されました。バックアップから復元してください: {backup_dir}') from exc
        raise
    result = quest_index(root)
    result['moved'] = [{'from': old, 'to': mappings[old]} for old in ordered_paths]
    result['backup_folder'] = backup_dir.relative_to(root).as_posix()
    return result
