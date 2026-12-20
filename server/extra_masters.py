"""Source CSV editors for Skill, Ability, Tactics, and Offline Item masters.

Only CSV structure and explicitly defined source-domain values are validated.
Runtime protobuf conversion / battle semantic readiness is NOT inferred.
Sources: design/game/{skill_master_csv,ability_master_csv,tactics_editor_csv_codes}.md
"""
from __future__ import annotations

import re
from pathlib import Path

from .storage import read_bytes, sha256, safe_relative, atomic_write
from . import master_effect_dictionary as effect_dictionary
from . import tools_core
from .master_paths import MASTER_ROOT, LEGACY_ROOT, default_master_path, writable_master_path, OFFLINE_ITEM_KIND, OFFLINE_ITEM_PATH

SKILL_COLUMNS = ('ID', 'Name', 'Description', 'MainEffect', 'SubEffect',
                 'MainEffectLevel', 'SubEffectLevel', 'ProbabilityLevel', 'IconID')
ABILITY_COLUMNS = ('ID', 'Name', 'Description', 'Effect', 'Condition',
                   'EffectLevel', 'Attribute')
TACTICS_COLUMNS = ('ID', 'Name', 'Description', 'TP', 'Target', 'LimitType',
                   'Limit', 'Effect', 'EffectLevel', 'Talent', 'IconID')
OFFLINE_ITEM_COLUMNS = ('ID', 'Name', 'IconFileName')
COLUMNS = {'skill': SKILL_COLUMNS, 'ability': ABILITY_COLUMNS, 'tactics': TACTICS_COLUMNS,
           OFFLINE_ITEM_KIND: OFFLINE_ITEM_COLUMNS}
DEFAULTS = {kind: default_master_path(kind) for kind in COLUMNS}
MAX_ROWS = 20000
MAX_BYTES = 8 * 1024 * 1024
OFFLINE_ITEM_NAMES = {1: '聖王石', 2: 'ゴールド', 3: '騎士ポイント', 4: '騎士メダル'}
HASH = re.compile(r'[0-9a-f]{64}\Z')


def _kind(kind: object) -> str:
    if not isinstance(kind, str) or kind not in COLUMNS:
        raise ValueError('編集対象のMaster種別が不正です。')
    return kind


def _path(root: Path, path: object, *, exists: bool = False, writing_kind: str | None = None) -> str:
    if not isinstance(path, str) or len(path) > 400 or not path.lower().endswith('.csv'):
        raise ValueError('CSV相対パスが不正です。')
    if writing_kind is not None:
        if not writable_master_path(writing_kind, path):
            raise ValueError(f'保存先は{MASTER_ROOT}/{writing_kind}/配下のCSVにしてください。旧配置のCSVは読み込み専用です。')
    elif not (path.startswith(MASTER_ROOT + '/') or path.startswith(LEGACY_ROOT + '/')):
        raise ValueError(f'CSVは{MASTER_ROOT}/または{LEGACY_ROOT}/配下から読み込んでください。')
    safe_relative(root, path, must_exist=exists)
    return path


def _decode(data: bytes) -> str:
    try:
        return data.decode('utf-8-sig')
    except UnicodeDecodeError as exc:
        raise ValueError('CSVのエンコーディングはUTF-8を指定してください。') from exc


def validate_rows(kind: object, rows: object, *, root: Path | None = None) -> dict:
    return tools_core.call('masters.validate', _editor_input(_kind(kind), rows, root))


def parse_csv(kind: object, data: bytes) -> list[list[str]]:
    if len(data) > MAX_BYTES:
        raise ValueError('CSVが読み込み上限を超えています。')
    return tools_core.call('masters.parse', {'kind': _kind(kind), 'csv': _decode(data)})


def csv_bytes(kind: object, rows: object, *, root: Path | None = None) -> bytes:
    result = tools_core.call('masters.encode', _editor_input(_kind(kind), rows, root))
    return result['csv'].encode('utf-8')


def metadata(kind: object, *, root: Path | None = None) -> dict:
    kind = _kind(kind)
    meta = effect_dictionary.inspect(root, kind) if root is not None and kind != OFFLINE_ITEM_KIND else {'rules': [], 'sha256': None}
    result = tools_core.call('masters.metadata', {'kind': kind, 'rules': meta['rules'], 'revision': meta['sha256']})
    result['columns'] = tuple(result['columns'])
    result['choices'] = {key: tuple(values) for key, values in result['choices'].items()}
    return result

def files(root: Path, kind: object) -> dict:
    kind = _kind(kind)
    if kind == OFFLINE_ITEM_KIND:
        path = safe_relative(root, OFFLINE_ITEM_PATH)
        return {'files': [{'path': OFFLINE_ITEM_PATH}] if path.is_file() and path.stat().st_size <= MAX_BYTES else []}
    found = []
    for parent in (MASTER_ROOT, LEGACY_ROOT):
        # Each master type has its own directory. Inspect direct CSV children,
        # without scanning unrelated types or following directory symlinks.
        folder = safe_relative(root, f'{parent}/{kind}/.anchor').parent
        if folder.is_dir():
            for child in sorted(folder.iterdir(), key=lambda p: p.name.casefold()):
                if child.is_file() and not child.is_symlink() and child.suffix.lower() == '.csv' and child.stat().st_size <= MAX_BYTES:
                    found.append({'path': child.relative_to(root).as_posix()})
                    if len(found) >= 500:
                        return {'files': found}
        # Older flat files remain discoverable as an explicit migration choice.
        legacy = safe_relative(root, f'{parent}/{kind}_master.csv')
        if legacy.is_file() and legacy.stat().st_size <= MAX_BYTES:
            found.append({'path': legacy.relative_to(root).as_posix()})
    return {'files': found}


def _editor_input(kind: str, rows: object, root: Path | None) -> dict:
    data = {'kind': kind, 'rows': rows}
    if root is not None and kind != OFFLINE_ITEM_KIND:
        data['rules'] = effect_dictionary.inspect(root, kind)['rules']
    return data


def open_master(root: Path, kind: object, path: object) -> dict:
    kind = _kind(kind)
    if kind == OFFLINE_ITEM_KIND and path != OFFLINE_ITEM_PATH:
        raise ValueError(f'読み込み先は{OFFLINE_ITEM_PATH}に固定されています。')
    relative = _path(root, path, exists=True)
    content = read_bytes(root, relative, MAX_BYTES)
    rows = parse_csv(kind, content)
    issues = []
    warnings = []
    try:
        checked = validate_rows(kind, rows, root=root)
        warnings = checked['warnings']
    except ValueError as exc:
        # An invalid input record should still be editable, so structural
        # problems block opening but field-level errors do not.
        issues = [str(exc)]
    return {**metadata(kind, root=root), 'path': relative, 'sha256': sha256(content),
            'rows': rows, 'count': len(rows), 'issues': issues, 'warnings': warnings}


def inspect(kind: object, rows: object, *, root: Path | None = None) -> dict:
    checked = validate_rows(kind, rows, root=root)
    return {key:value for key,value in checked.items() if key != 'rows'} | {'valid': True}


def analyze_descriptions(root: Path, kind: object, rows: object, dictionary_sha256: object) -> list[dict]:
    schema = metadata(kind, root=root)
    if schema['dictionary_sha256'] != dictionary_sha256:
        raise ValueError('効果辞書が外部で更新されています。再読込してください。')
    return tools_core.call('masters.description_batch', {'kind': schema['kind'], 'rows': rows, 'schema': schema})


def save_master(root: Path, kind: object, request: object) -> dict:
    kind = _kind(kind)
    if not isinstance(request, dict) or set(request) != {'path', 'rows', 'expected_sha256'}:
        raise ValueError('保存要求のフィールドが不正です。')
    if kind == OFFLINE_ITEM_KIND and request['path'] != OFFLINE_ITEM_PATH:
        raise ValueError(f'保存先は{OFFLINE_ITEM_PATH}に固定されています。')
    relative = _path(root, request['path'], writing_kind=kind)
    expected = request['expected_sha256']
    if expected is not None and (not isinstance(expected, str) or not HASH.fullmatch(expected)):
        raise ValueError('保存競合チェックの情報が不正です。')
    content = csv_bytes(kind, request['rows'], root=root)
    return atomic_write(root, relative, content, expected_hash=expected,
                        overwrite=expected is not None)
