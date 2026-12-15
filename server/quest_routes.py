"""Author explicit Quest route mappings, never infer actual story/Scene bindings.

The distribution contract is a flat string -> u32 JSON object. The current
editor supports verified runtime keys that equal unique saved Scene button
names; UI-08 has not yet defined any other extraction convention.
"""
from __future__ import annotations

import csv
from collections.abc import Sequence
import io
import json
from decimal import Decimal
import re
from pathlib import Path

from engines.json_encoding import compact_json_bytes
from engines.quest.quest_core import QuestError, parse_json_bytes, serialize_quest
from . import scene_logic
from .storage import MAX_READ, StorageError, atomic_write, read_bytes, safe_relative, sha256

ROUTE_PATH = 'out/data/quest/quest_routes.json'
SCENE_PATH = 'out/scene/quest_select.json'
MAX_ID = 2**32 - 1
MAX_ROWS = 50_000
MAX_BYTES = 5 * 1024 * 1024
MAX_SHOW_DEPTH = 8
ID_PATTERN = re.compile(r'0|[1-9][0-9]{0,9}')
CSV_HEADER = ['button_key', 'quest_id']
STORY_RANGES = (
    ('オルタンシア伝', 1, 111, 122, 0),
    ('オルタンシア伝', 2, 123, 134, 0),
    ('オルタンシア伝', 3, 135, 150, 0),
    ('オルタンシア伝', 3, 195, 197, 0),
    ('外伝', 1, 251, 262, 0),
    ('外伝', 2, 263, 273, 0),
    ('外伝', 3, 274, 289, 0),
    ('ゼロ', 1, 0, 15, 110000),
    ('リローデッド', 1, 16, 26, 110000),
)


def classify(ident: int) -> dict | None:
    """Arithmetic candidate only, not evidence that an episode exists."""
    for kind, part, low, high, offset in STORY_RANGES:
        incremental, episode = divmod(ident - offset, 100)
        if low <= incremental <= high:
            return {'kind': kind, 'part': part, 'incremental': f'{incremental:02d}' if offset else str(incremental),
                    'episode': episode}
    return None


def _id(text: str) -> int:
    if not isinstance(text, str) or not ID_PATTERN.fullmatch(text) or int(text) > MAX_ID:
        raise StorageError(f'QuestIDは正規10進表記のu32整数が必要です: {text!r}')
    return int(text)


def mapping(rows: object) -> dict[str, int]:
    if type(rows) is not list or len(rows) > MAX_ROWS:
        raise StorageError(f'辞書は最大{MAX_ROWS}件の配列で指定してください。')
    result = {}
    for i, row in enumerate(rows, 1):
        if type(row) is not list or len(row) != 2:
            raise StorageError(f'{i}件目: ボタンキーとQuestIDの2項目が必要です。')
        key, ident = row
        if type(key) is not str or not key or not key.strip():
            raise StorageError(f'{i}件目: 空のボタンキーは使用できません。')
        if key in result:
            raise StorageError(f'{i}件目: ボタンキーが重複しています: {key!r}')
        if type(ident) is not int or not 0 <= ident <= MAX_ID:
            raise StorageError(f'{i}件目: QuestIDはu32整数が必要です: {ident!r}')
        result[key] = ident
    # UTF-8 encodability and storage bound are checked before any write.
    if len(compact_json_bytes(result)) > MAX_BYTES:
        raise StorageError('辞書の保存容量が上限を超えています。')
    return result


def parse(raw: bytes) -> dict[str, int]:
    obj = parse_json_bytes(raw)
    if type(obj) is not dict:
        raise StorageError('Quest遷移辞書はJSON Objectで指定してください。')
    return mapping([[key, value] for key, value in obj.items()])


def import_rows(text: object, fmt: object) -> list[list]:
    if type(text) is not str or len(text.encode('utf-8')) > MAX_BYTES:
        raise StorageError('取込内容が大きすぎます。')
    if fmt == 'json':
        return [[key, ident] for key, ident in parse(text.encode('utf-8')).items()]
    if fmt not in ('csv', 'tsv'):
        raise StorageError('取込形式が不正です。')
    reader = csv.reader(io.StringIO(text.removeprefix('\ufeff'), newline=''),
                        delimiter=',' if fmt == 'csv' else '\t', strict=True)
    try:
        if next(reader, None) != CSV_HEADER:
            raise StorageError('先頭行に button_key,quest_id の2列が必要です。')
        rows = []
        for row in reader:
            if len(row) != 2:
                raise StorageError(f'{reader.line_num}行目: 2列が必要です。')
            rows.append([row[0], _id(row[1])])
            if len(rows) > MAX_ROWS:
                raise StorageError('取込件数が上限を超えています。')
    except csv.Error as exc:
        raise StorageError(f'CSV/TSVの形式が不正です: {exc}') from exc
    return [[key, ident] for key, ident in mapping(rows).items()]


def scene_buttons(raw: bytes) -> tuple[list[str], list[str]]:
    """Collect exact names, including event-added buttons; never guess actions."""
    # Scene has a different (32 MiB) existing storage limit than Quest.
    def unique_pairs(pairs):
        obj = {}
        for key, value in pairs:
            if key in obj:
                raise StorageError(f'SceneのJSONキーが重複しています: {key!r}')
            obj[key] = value
        return obj

    def reject_constant(value):
        raise StorageError(f'Sceneの非有限数値は使用できません: {value}')

    if len(raw) > MAX_READ:
        raise StorageError('Sceneの容量が上限を超えています。')
    doc = json.loads(raw.decode('utf-8-sig'), object_pairs_hook=unique_pairs,
                     parse_float=Decimal, parse_constant=reject_constant)
    if type(doc) is not dict or type(doc.get('version')) is not int or doc['version'] != 2 or doc.get('scene') != 'quest_select':
        raise StorageError('quest_selectのScene v2原本が必要です。')
    assets = doc.get('assets')
    ui = assets.get('ui') if type(assets) is dict else None
    if type(ui) is not dict or type(ui.get('button')) is not dict or type(ui.get('toggle button', {})) is not dict:
        raise StorageError('quest_selectのボタン定義が不正です。')
    identifiers = {}
    occurrences = []

    def add(name, record):
        if type(name) is not str or not name.strip() or type(record) is not dict:
            raise StorageError('Sceneのボタン名・定義が不正です。')
        occurrences.append(identifiers.setdefault(name, len(identifiers)))

    for name, record in ui['button'].items():
        add(name, record)
    pending = [(record, 0) for record in ui.get('toggle button', {}).values()]
    while pending:
        record, depth = pending.pop()
        if type(record) is not dict or type(record.get('events', [])) is not list:
            raise StorageError('Sceneのトグルイベントが不正です。')
        for event in record.get('events', []):
            if type(event) is not dict:
                raise StorageError('Sceneのイベントが不正です。')
            if event.get('type') != 'show':
                continue
            spec = event.get('asset')
            if type(spec) is not dict or depth >= MAX_SHOW_DEPTH:
                raise StorageError('Sceneの追加表示イベントが不正です。')
            group, name, data = spec.get('group'), spec.get('name'), spec.get('data')
            if group == 'button':
                add(name, data)
            elif group == 'toggle button':
                pending.append((data, depth + 1))
    if not occurrences:
        return [], []
    # Use integer identifiers on the bridge. Exact authored names remain in Python,
    # including Unicode and JSON escape sequences.
    encoded = '\n'.join(map(str, occurrences)).encode('ascii')
    try:
        unique, ambiguous = scene_logic.call('classify-buttons', encoded)
    except ValueError as error:
        raise StorageError(f'Sceneのボタン参照を検証できませんでした: {error}') from error
    names = list(identifiers)
    return sorted(names[index] for index in unique), sorted(names[index] for index in ambiguous)


def _scene(root: Path) -> tuple[list[str], list[str], str | None]:
    if not safe_relative(root, SCENE_PATH).exists():
        return [], [], None
    raw = read_bytes(root, SCENE_PATH, MAX_READ)
    buttons, ambiguous = scene_buttons(raw)
    return buttons, ambiguous, sha256(raw)


def _quest_ids(root: Path) -> list[int]:
    folder = safe_relative(root, 'out/quest/.anchor').parent
    if not folder.exists():
        return []
    ids = []
    for path in folder.iterdir():
        if path.is_symlink():
            raise StorageError('Questフォルダーにシンボリックリンクが含まれています。')
        if path.is_file() and path.suffix == '.json' and ID_PATTERN.fullmatch(path.stem) and int(path.stem) <= MAX_ID:
            ids.append(int(path.stem))
            if len(ids) > MAX_ROWS:
                raise StorageError('Quest件数が上限を超えています。')
    return sorted(ids)


def open_editor(root: Path) -> dict:
    buttons, ambiguous, scene_hash = _scene(root)
    target = safe_relative(root, ROUTE_PATH)
    raw = read_bytes(root, ROUTE_PATH, MAX_BYTES) if target.exists() else None
    routes = parse(raw) if raw is not None else {}
    return {'rows': [[key, ident] for key, ident in routes.items()],
            'sha256': sha256(raw) if raw is not None else None,
            'scene_sha256': scene_hash, 'buttons': buttons, 'ambiguous': ambiguous,
            'quests': [{'id': ident, 'story': classify(ident)} for ident in _quest_ids(root)],
            'path': ROUTE_PATH}


def check_references(routes: dict[str, int], buttons: list[str], quest_ids: set[int],
                     ambiguous: Sequence[str] = ()) -> None:
    if not routes:
        return
    rows = list(routes.items())
    indices = {key: index for index, (key, _) in enumerate(rows)}
    button_indices = [indices[key] for key in buttons if key in indices]
    for key in ambiguous:
        if key in indices:
            button_indices.extend((indices[key], indices[key]))
    targets = list(routes.values())
    try:
        issues = scene_logic.call('validate-quest-routes', {
            'targets': targets, 'buttons': button_indices, 'known': sorted(quest_ids.intersection(targets)),
        })
    except ValueError as error:
        raise StorageError(f'Quest遷移辞書の参照を検証できませんでした: {error}') from error
    errors = []
    for index, issue in issues:
        key, ident = rows[index]
        if issue == 'button':
            errors.append(f'{key!r}: 実Sceneに一意な同名ボタンがありません。')
        else:
            errors.append(f'{key!r}: Quest {ident}.json がありません。')
    if errors:
        raise StorageError('Quest遷移辞書の参照を確認してください。\n' + '\n'.join(errors))


def validate(root: Path, rows: object, scene_sha256: object) -> dict:
    routes = mapping(rows)
    buttons, ambiguous, current_hash = _scene(root)
    if scene_sha256 != current_hash:
        raise StorageError('Scene原本が変更されました。再読込して対応を確認してください。')
    if routes and current_hash is None:
        raise StorageError(f'{SCENE_PATH} がありません。')
    check_references(routes, buttons, set(_quest_ids(root)), ambiguous)
    for ident in sorted(set(routes.values())):
        path = f'out/quest/{ident}.json'
        try:
            serialize_quest(parse_json_bytes(read_bytes(root, path, MAX_BYTES)))
        except (ValueError, OSError, QuestError) as exc:
            raise StorageError(f'{path}: {exc}') from exc
    if current_hash is not None and sha256(read_bytes(root, SCENE_PATH, MAX_READ)) != current_hash:
        raise StorageError('検証中にScene原本が変更されました。再読込してください。')
    return {'count': len(routes), 'quest_count': len(set(routes.values()))}


def save(root: Path, data: dict) -> dict:
    if set(data) != {'rows', 'expected_sha256', 'scene_sha256', 'confirmed'} or data['confirmed'] is not True:
        raise StorageError('正式なボタンキー・実在Questの対応を確認してください。')
    validate(root, data['rows'], data['scene_sha256'])
    content = compact_json_bytes(mapping(data['rows']))
    return atomic_write(root, ROUTE_PATH, content, expected_hash=data['expected_sha256'], overwrite=data['expected_sha256'] is not None)
