"""Offline gacha distribution editor: strict specification and lossless JSON output.

Sources: design/game/gacha_master_json.md and specification/game/gacha.md.
No draw RNG or account/ownership logic is implemented in this editing tool.
"""
from __future__ import annotations

import json
import re
from pathlib import Path

from . import tools_core
from .storage import StorageError, atomic_write, list_files, read_bytes, safe_relative, sha256

RARITIES = ('R', 'SR', 'SSR', 'UR')
KIND_FILE = {'rare': 'gacha_rare_0.json', 'normal': 'gacha_normal_0.json'}
NORMAL_WEIGHTS = {'R': 81, 'SR': 13, 'SSR': 4, 'UR': 2}
RARE_TENTH_WEIGHTS = {'R': 0, 'SR': 88, 'SSR': 8, 'UR': 4}
CSV_COLUMNS = ('ID', 'Attribute', 'BP', 'HP', 'Attack', 'Defence', 'Speed',
               'Skill', 'UF', 'Tactics1', 'Tactics2', 'Characteristic',
               'KnightSkill', 'SupportSkill')
CSV_ROOTS = ('out', 'assets')
MAX_CHARACTER_MASTER_BYTES = 16 * 1024 * 1024
MAX_CHARACTER_ROWS = 150_000
MAX_CSV_CHOICES = 3000
MAX_GACHA_BYTES = 6 * 1024 * 1024
BASE_RADIX = 10_000
BP_RADIX = 100_000
MAX_CHARACTER_ID = 9_929_999


def validate_character_id(identifier: int, bp: int | None = None) -> tuple[int, int, int]:
    result = tools_core.call('character.id_parts', {'id': identifier, 'bp': bp})
    return result['variant'], result['flag'], result['base']


def _gacha_path(kind: object, gacha_id: object) -> str:
    if kind not in KIND_FILE or type(gacha_id) is not int or gacha_id != 0:
        raise ValueError('初版で編集可能なガチャは、聖王石・騎士ポイントの常設ID 0のみです。')
    return 'assets/gacha/' + KIND_FILE[kind]


def _csv_path(root: Path, relative: object) -> str:
    if not isinstance(relative, str) or len(relative) > 400 or not relative.lower().endswith('.csv'):
        raise ValueError('Character Master CSVのパスを指定してください。')
    parts = relative.split('/')
    if not any(parts[:len(base.split('/'))] == base.split('/') and
               len(parts) > len(base.split('/')) for base in CSV_ROOTS):
        raise ValueError('CSVはassetsまたはoutの配下から選択してください。')
    safe_relative(root, relative, must_exist=True)
    return relative


def master_files(root: Path) -> dict:
    candidates: dict[str, int] = {}
    for prefix in CSV_ROOTS:
        folder = safe_relative(root, prefix + '/.list_anchor').parent
        if not folder.is_dir():
            continue
        for row in list_files(folder, frozenset({'.csv'}), limit=MAX_CSV_CHOICES, depth=9):
            if row['size'] <= MAX_CHARACTER_MASTER_BYTES:
                candidates.setdefault(prefix + '/' + row['path'], row['size'])
    entries = sorted(({'path': path, 'size': size} for path, size in candidates.items()),
                     key=lambda x: (0 if x['path'].startswith('out/data/character/') else 1 if x['path'].startswith('assets/data/character/') else 2, x['path'].casefold()))
    return {'files': entries[:MAX_CSV_CHOICES]}


def load_master(root: Path, relative: object) -> dict:
    relative = _csv_path(root, relative)
    data = read_bytes(root, relative, MAX_CHARACTER_MASTER_BYTES)
    try:
        text = data.decode('utf-8-sig')
    except UnicodeDecodeError:
        try:
            text = data.decode('cp932')
        except UnicodeDecodeError as exc:
            raise ValueError('CSVの文字コードはUTF-8またはCP932が必要です。') from exc
    ids = tools_core.call('gacha.master_ids', {'csv': text})
    return {'path': relative, 'sha256': sha256(data), 'count': len(ids), 'ids': ids}


def validate_table(table: object, valid_ids: set[int]) -> dict:
    return tools_core.call('gacha.validate', {'table': table, 'valid_ids': sorted(valid_ids)})


def read_table(root: Path, kind: object, gacha_id: object = 0) -> dict:
    path = _gacha_path(kind, gacha_id)
    target = safe_relative(root, path)
    content = None
    if target.is_file():
        try:
            content = read_bytes(root, path, MAX_GACHA_BYTES).decode('utf-8')
        except UnicodeDecodeError as exc:
            raise ValueError('ガチャJSONを解析できません。') from exc
    return tools_core.call('gacha.read', {'kind': kind, 'id': gacha_id, 'content': content})

def list_tables(root: Path) -> dict:
    return {'tables': [dict(kind=kind, id=0, **{
        'path': _gacha_path(kind, 0),
        'exists': safe_relative(root, _gacha_path(kind, 0)).is_file()})
        for kind in KIND_FILE]}


def _checked_master(root: Path, master_path: object, master_sha256: object) -> dict:
    if not isinstance(master_sha256, str) or not re.fullmatch(r'[0-9a-f]{64}', master_sha256):
        raise ValueError('Character Master CSVを読み込んでください。')
    master = load_master(root, master_path)
    if master['sha256'] != master_sha256:
        raise ValueError('Character Master CSVが更新されています。再読込してください。')
    return master


def prepare(root: Path, table: object, master_path: object, master_sha256: object) -> tuple[dict, dict]:
    master = _checked_master(root, master_path, master_sha256)
    return validate_table(table, set(master['ids'])), master

def save_table(root: Path, request: object) -> dict:
    if not isinstance(request, dict) or set(request) != {
        'kind', 'id', 'table', 'master_path', 'master_sha256', 'expected_sha256'}:
        raise ValueError('ガチャ保存リクエストの項目が不正です。')
    path = _gacha_path(request['kind'], request['id'])
    master = _checked_master(root, request['master_path'], request['master_sha256'])
    plan = tools_core.call('gacha.encode', {'table': request['table'], 'valid_ids': master['ids']})
    old_hash = request['expected_sha256']
    if old_hash is not None and (not isinstance(old_hash, str) or not re.fullmatch(r'[0-9a-f]{64}', old_hash)):
        raise ValueError('元ファイルの確認情報が不正です。')
    encoded = plan['content'].encode('utf-8')
    result = atomic_write(root, path, encoded, expected_hash=old_hash, overwrite=old_hash is not None)
    return {**result, 'summary': plan['summary']}


def display_names(root: Path, ids: list[int]) -> dict[str, str]:
    """Display-only character names from individual collections and group files.

    Never infer rarity or alter a Character Master record based on these files.
    Missing/invalid user assets are a presentation fallback, not a validation error.
    """
    groups = tools_core.call('character.collection_groups', {'ids': [i for i in ids if type(i) is int and 0 <= i <= 0xffffffff]})
    collections = {}
    for key in ('CUT', 'STICK', 'HIT', 'SHOOT', *groups):
        relative = f'assets/memorial/json/collection/{key}.json'
        try:
            data = json.loads(read_bytes(root, relative, MAX_CHARACTER_MASTER_BYTES).decode('utf-8-sig'))
            if isinstance(data, dict):
                if key in groups:
                    collections[key] = {field: data.get(field) for field in ('name', 'charaNo')}
                else:
                    rows = data.get('unitList')
                    if isinstance(rows, list):
                        collections[key] = {'unitList': [
                            {'charaName': row.get('charaName')} if isinstance(row, dict) else None
                            for row in rows
                        ]}
        except (OSError, StorageError, ValueError, UnicodeError, json.JSONDecodeError):
            continue
    return tools_core.call('character.display_names', {'ids': [i for group in groups.values() for i in group], 'collections': collections})
