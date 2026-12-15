"""Offline gacha distribution editor: strict specification and lossless JSON output.

Sources: design/game/gacha_master_json.md and specification/game/gacha.md.
No draw RNG or account/ownership logic is implemented in this editing tool.
"""
from __future__ import annotations

from engines.json_encoding import compact_json_bytes

import csv
import io
import json
import re
from pathlib import Path

from . import tools_core
from .csv_diagnostics import check_header, check_columns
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
    if type(identifier) is not int or not 0 <= identifier <= MAX_CHARACTER_ID:
        raise ValueError('CharacterID: 有効な合成IDの整数（最大9929999）が必要です。')
    variant, remainder = divmod(identifier, BP_RADIX)
    flag, base = divmod(remainder, BASE_RADIX)
    if flag not in (0, 1, 2) or not 1000 <= base <= 9999:
        raise ValueError(f'CharacterID {identifier}: 種別0～2・基礎ID1000～9999が必要です。')
    if bp is not None and variant and variant != bp:
        raise ValueError(f'CharacterID {identifier}: BP違い識別 {variant} とBP {bp} が一致しません。')
    return variant, flag, base

ID_PATTERN = re.compile(r'(?:0|[1-9][0-9]*)\Z')
SIGNED_INTEGER = re.compile(r'[+-]?[0-9]+\Z')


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
    rows = csv.reader(io.StringIO(text, newline=''))
    try:
        header = next(rows)
    except StopIteration:
        raise ValueError('Character Master CSVが空です。') from None
    check_header([column.strip() for column in header], CSV_COLUMNS, 'ガチャ参照Character Master CSV')
    ids: set[int] = set()
    for lineno, row in enumerate(rows, start=2):
        if lineno > MAX_CHARACTER_ROWS + 1:
            raise ValueError('Character Master CSVの行数が上限を超えました。')
        row = check_columns(row, CSV_COLUMNS, lineno, 'ガチャ参照Character Master CSV')
        for field, value in zip(CSV_COLUMNS, row):
            if not SIGNED_INTEGER.fullmatch(value.strip()):
                raise ValueError(f'Character Master CSV {lineno}行目の{field}: 整数が必要です。実際: {value!r}')
        values = [int(cell.strip()) for cell in row]
        identifier, attribute, bp, hp, attack, defence, speed = values[:7]
        try:
            validate_character_id(identifier, bp)
        except ValueError as exc:
            raise ValueError(f'Character Master CSV {lineno}行目: {exc}') from exc
        if identifier in ids:
            raise ValueError(f'Character Master CSVのID {identifier}が重複しています。')
        for field, value, low, high in (('Attribute', attribute, 0, 3),
                                        ('BP', bp, 0, 99),
                                        ('HP', hp, 0, 4294967295),
                                        ('Attack', attack, 0, 65535),
                                        ('Defence', defence, 0, 65535),
                                        ('Speed', speed, 0, 32)):
            if not low <= value <= high:
                raise ValueError(f'Character Master CSV {lineno}行目の{field}: '
                                 f'期待{low}～{high}、実際: {value}')
        ids.add(identifier)
    if not ids:
        raise ValueError('Character Master CSVにキャラクターがありません。')
    return {'path': relative, 'sha256': sha256(data), 'count': len(ids), 'ids': sorted(ids)}


def validate_table(table: object, valid_ids: set[int]) -> dict:
    if not isinstance(table, dict) or set(table) != set(RARITIES):
        raise ValueError('排出テーブルにはR・SR・SSR・URの4キーだけが必要です。')
    used: set[int] = set()
    summary: dict[str, dict] = {}
    for rarity in RARITIES:
        candidates = table[rarity]
        if not isinstance(candidates, list) or not candidates:
            raise ValueError(f'{rarity}には1件以上のCharacterIDが必要です。')
        for ident in candidates:
            validate_character_id(ident)
            if ident in used:
                raise ValueError(f'CharacterID {ident}が同一テーブル内で重複しています。')
            if ident not in valid_ids:
                raise ValueError(f'CharacterID {ident}は選択したCharacter Master CSVに存在しません。')
            used.add(ident)
        summary[rarity] = {'count': len(candidates),
                           'normal_percent_per_character': NORMAL_WEIGHTS[rarity] / len(candidates),
                           'rare_tenth_percent_per_character': RARE_TENTH_WEIGHTS[rarity] / len(candidates)}
    return {'valid': True, 'total': len(used), 'rarities': summary,
            'normal_weights': NORMAL_WEIGHTS,
            'rare_tenth_weights': RARE_TENTH_WEIGHTS}


def read_table(root: Path, kind: object, gacha_id: object = 0) -> dict:
    path = _gacha_path(kind, gacha_id)
    target = safe_relative(root, path)
    if not target.is_file():
        return {'path': path, 'exists': False, 'sha256': None,
                'table': {rarity: [] for rarity in RARITIES}}
    raw = read_bytes(root, path, MAX_GACHA_BYTES)

    def unique_keys(pairs: list[tuple]) -> dict:
        result: dict = {}
        for key, value in pairs:
            if key in result:
                raise ValueError(f'JSONのキー {key} が重複しています。')
            result[key] = value
        return result

    try:
        parsed = json.loads(raw.decode('utf-8-sig'), object_pairs_hook=unique_keys,
                            parse_constant=lambda name: (_ for _ in ()).throw(ValueError(name)))
    except (UnicodeError, json.JSONDecodeError, ValueError) as exc:
        raise ValueError('ガチャJSONを解析できません: ' + str(exc)) from exc
    if not isinstance(parsed, dict) or set(parsed) != set(RARITIES) or any(
            not isinstance(parsed[rarity], list) for rarity in RARITIES):
        raise ValueError('ガチャJSONのルートは4レアリティの配列が必要です。')
    return {'path': path, 'exists': True, 'sha256': sha256(raw), 'table': parsed}


def list_tables(root: Path) -> dict:
    return {'tables': [dict(kind=kind, id=0, **{
        'path': _gacha_path(kind, 0),
        'exists': safe_relative(root, _gacha_path(kind, 0)).is_file()})
        for kind in KIND_FILE]}


def prepare(root: Path, table: object, master_path: object, master_sha256: object) -> tuple[dict, dict]:
    if not isinstance(master_sha256, str) or not re.fullmatch(r'[0-9a-f]{64}', master_sha256):
        raise ValueError('Character Master CSVを読み込んでください。')
    master = load_master(root, master_path)
    if master['sha256'] != master_sha256:
        raise ValueError('Character Master CSVが更新されています。再読込してください。')
    binary = tools_core.selected_binary()
    if binary is None:
        return validate_table(table, set(master['ids'])), master
    return tools_core.call('gacha.validate', {'table': table, 'valid_ids': master['ids']}, binary), master


def save_table(root: Path, request: object) -> dict:
    if not isinstance(request, dict) or set(request) != {
        'kind', 'id', 'table', 'master_path', 'master_sha256', 'expected_sha256'}:
        raise ValueError('ガチャ保存リクエストの項目が不正です。')
    path = _gacha_path(request['kind'], request['id'])
    summary, _ = prepare(root, request['table'], request['master_path'], request['master_sha256'])
    old_hash = request['expected_sha256']
    if old_hash is not None and (not isinstance(old_hash, str) or not re.fullmatch(r'[0-9a-f]{64}', old_hash)):
        raise ValueError('元ファイルの確認情報が不正です。')
    encoded = compact_json_bytes({key: request['table'][key] for key in RARITIES})
    if len(encoded) > MAX_GACHA_BYTES:
        raise ValueError('ガチャテーブルが保存サイズ上限を超えています。')
    result = atomic_write(root, path, encoded, expected_hash=old_hash, overwrite=old_hash is not None)
    return {**result, 'summary': summary}


def display_names(root: Path, ids: list[int]) -> dict[str, str]:
    """Optional, display-only character names from the four fixed collection files.

    Never infer rarity or alter a Character Master record based on these files.
    Missing/invalid user assets are a presentation fallback, not a validation error.
    """
    source = {1: 'CUT', 2: 'STICK', 3: 'HIT', 4: 'SHOOT'}
    selected: dict[int, list[tuple[int, int]]] = {prefix: [] for prefix in source}
    for identifier in ids:
        try:
            _, _, base = validate_character_id(identifier)
        except ValueError:
            continue
        if 1000 <= base <= 4999:
            prefix, tail = divmod(base, 1000)
            if prefix in source and 1 <= tail <= 999:
                selected[prefix].append((identifier, tail - 1))
    names: dict[str, str] = {}
    for prefix, entries in selected.items():
        if not entries:
            continue
        relative = 'assets/memorial/json/collection/' + source[prefix] + '.json'
        try:
            data = json.loads(read_bytes(root, relative, MAX_CHARACTER_MASTER_BYTES).decode('utf-8'))
            records = data.get('unitList') if isinstance(data, dict) else None
            if not isinstance(records, list):
                continue
            for identifier, index in entries:
                if index >= len(records) or not isinstance(records[index], dict):
                    continue
                name = records[index].get('charaName')
                if isinstance(name, str) and name:
                    names[str(identifier)] = name
        except (OSError, StorageError, ValueError, UnicodeError, json.JSONDecodeError):
            continue
    return names
