"""Editor for the exact 14-integer Character Master CSV source schema.

Source: design/game/character_master_csv.md in specifications(20261201-143302).zip.
The editor never adds name, title, rarity or derived protobuf fields to CSV.
"""
from __future__ import annotations

import csv
import io
import json
import re
from pathlib import Path

from . import tools_core
from .storage import read_bytes, atomic_write, sha256, safe_relative
from .csv_diagnostics import check_header, check_columns
from .gacha_tables import CSV_COLUMNS, CSV_ROOTS, MAX_CHARACTER_MASTER_BYTES, display_names, validate_character_id, MAX_CHARACTER_ID
from .master_paths import MASTER_ROOT, LEGACY_ROOT, default_master_path, writable_master_path

COLUMNS = CSV_COLUMNS
MAX_ROWS = 20_000
U32 = 0xFFFFFFFF
U16 = 0xFFFF
ASCII_INTEGER = re.compile(r'[0-9]+\Z')
SKILL_HEADER = ('ID', 'Name', 'Description', 'MainEffect', 'SubEffect',
                'MainEffectLevel', 'SubEffectLevel', 'ProbabilityLevel')
SPRITE_FOLDER = 'assets/image/character/sprite'
COLLECTION_FOLDER = 'assets/memorial/json/collection'
MAX_SPRITE_FILENAME_BYTES = 255
DEFAULT_PATH = default_master_path('character')
SKILL_MASTER_PATHS = (default_master_path('skill'),
                      f'{MASTER_ROOT}/skill_master.csv',
                      f'{LEGACY_ROOT}/skill/skill_master.csv',
                      f'{LEGACY_ROOT}/skill_master.csv')


def _path(root: Path, path: object, *, exists: bool, writing: bool = False) -> str:
    if not isinstance(path, str) or len(path) > 400 or not path.lower().endswith('.csv'):
        raise ValueError('CSVの相対パスを指定してください。')
    if writing and not writable_master_path('character', path):
        raise ValueError(f'Character Masterの保存先は{MASTER_ROOT}/character/配下です。旧配置は読み込み専用です。')
    parts = path.split('/')
    if not any(parts[:len(parent.split('/'))] == parent.split('/') and
               len(parts) > len(parent.split('/')) for parent in CSV_ROOTS):
        raise ValueError('CSVの保存先はassets/またはout/配下に限定されています。')
    safe_relative(root, path, must_exist=exists)
    return path


def master_files(root: Path) -> dict:
    """List Character CSV candidates under each data/character directory."""
    found = []
    for prefix in (MASTER_ROOT, LEGACY_ROOT):
        folder = safe_relative(root, prefix + '/character/.anchor').parent
        if folder.is_dir():
            for child in sorted(folder.iterdir(), key=lambda p: p.name.casefold()):
                if child.is_file() and not child.is_symlink() and child.suffix.lower() == '.csv' and child.stat().st_size <= MAX_CHARACTER_MASTER_BYTES:
                    found.append({'path': child.relative_to(root).as_posix(), 'size': child.stat().st_size})
                    if len(found) >= 3000:
                        return {'files': found}
        # Preserve discoverability of the original flat Character CSV.
        legacy = safe_relative(root, prefix + '/character_master.csv')
        if legacy.is_file() and legacy.stat().st_size <= MAX_CHARACTER_MASTER_BYTES:
            found.append({'path': legacy.relative_to(root).as_posix(), 'size': legacy.stat().st_size})
    return {'files': found}


def _decode(data: bytes) -> str:
    for encoding in ('utf-8-sig', 'cp932'):
        try:
            return data.decode(encoding)
        except UnicodeDecodeError:
            continue
    raise ValueError('CSVはUTF-8またはCP932で読み込める必要があります。')


def _positive_int(value: object, column: str, row: int, maximum: int = U32) -> int:
    # Deliberately reject floats, bool, exponent notation, signed and fullwidth numerals.
    if type(value) is int:
        number = value
    elif isinstance(value, str) and ASCII_INTEGER.fullmatch(value.strip()):
        number = int(value.strip())
    else:
        raise ValueError(f'{row}行目の{column}: 半角数字の0以上の整数が必要です。実際: {value!r}')
    if not 0 <= number <= maximum:
        raise ValueError(f'{row}行目の{column}: 期待0～{maximum}、実際: {number}')
    return number


def validate_rows(rows: object, *, skill_ids: set[int] | None = None,
                  require_skill_reference: bool = False, tactics_ids: set[int] | None = None,
                  require_tactics_reference: bool = False) -> list[list[int]]:
    if not isinstance(rows, list) or len(rows) > MAX_ROWS:
        raise ValueError(f'行数は最大{MAX_ROWS}件です。')
    output: list[list[int]] = []
    ids = set()
    for index, row in enumerate(rows, 2):
        if not isinstance(row, list) or len(row) != len(COLUMNS):
            raise ValueError(f'{index}行目: 期待{len(COLUMNS)}列、実際{len(row) if isinstance(row,list) else type(row).__name__}。列順: {",".join(COLUMNS)}')
        values = [_positive_int(value, column, index,
                              3 if column == 'Attribute' else
                              99 if column == 'BP' else
                              U16 if column in ('Attack', 'Defence', 'Tactics1', 'Tactics2') else
                              32 if column == 'Speed' else
                              MAX_CHARACTER_ID if column == 'ID' else
                              U32 - 1 if column in ('Skill', 'UF') else U32)
                  for column, value in zip(COLUMNS, row)]
        ident = values[0]
        try:
            validate_character_id(ident, values[2])
        except ValueError as exc:
            raise ValueError(f'{index}行目: {exc}') from exc
        if ident in ids:
            raise ValueError(f'{index}行目のID（CharacterID）: {ident} が前の行と重複しています。')
        ids.add(ident)
        if values[7] != 0 and values[7] == values[8]:
            raise ValueError(f'{index}行目: SkillとUFに同一の非ゼロIDを指定できません。')
        if require_skill_reference and skill_ids is None:
            raise ValueError('保存前にout/data/skill/skill_master.csvを配置してください。')
        if skill_ids is not None:
            for column, value in (('Skill', values[7]), ('UF', values[8])):
                if value and value not in skill_ids:
                    raise ValueError(f'{index}行目: {column} ID {value}はSkill Masterに存在しません。')
        for column, value in zip(('Tactics1', 'Tactics2'), values[9:11]):
            if value and require_tactics_reference and tactics_ids is None:
                raise ValueError('保存前にout/data/tactics/tactics_master.csvを配置してください。')
            if value and tactics_ids is not None and value not in tactics_ids:
                raise ValueError(f'{index}行目: {column} ID {value}はTactics Masterに存在しません。')
        output.append(values)
    return output


def _read_skill_ids(root: Path) -> set[int] | None:
    relative = next((candidate for candidate in SKILL_MASTER_PATHS
                     if safe_relative(root, candidate).is_file()), None)
    if relative is None:
        return None
    rows = csv.reader(io.StringIO(_decode(read_bytes(root, relative, MAX_CHARACTER_MASTER_BYTES)), newline=''), strict=True)
    check_header([part.strip() for part in next(rows, [])], SKILL_HEADER, 'Skill Master CSV')
    ids: set[int] = set()
    for line, row in enumerate(rows, 2):
        row = check_columns(row, SKILL_HEADER, line, 'Skill Master CSV')
        ident = _positive_int(row[0], 'SkillID', line, U32-1)
        if ident == 0 or ident in ids:
            raise ValueError(f'Skill Master {line}行目のIDが不正です。')
        ids.add(ident)
    return ids


def _read_tactics_ids(root: Path) -> set[int] | None:
    from .extra_masters import parse_csv
    path = default_master_path('tactics')
    if not safe_relative(root, path).is_file():
        return None
    rows = parse_csv('tactics', read_bytes(root, path, MAX_CHARACTER_MASTER_BYTES))
    ids = set()
    for line, row in enumerate(rows, 2):
        ident = _positive_int(row[0], 'TacticsID', line, U16)
        if ident == 0 or ident in ids:
            raise ValueError(f'Tactics Master {line}行目のIDが不正です。')
        ids.add(ident)
    return ids


def csv_bytes(rows: list[list[int]]) -> bytes:
    buffer = io.StringIO(newline='')
    writer = csv.writer(buffer, lineterminator='\n')
    writer.writerow(COLUMNS)
    writer.writerows(rows)
    return buffer.getvalue().encode('utf-8')


def parse_csv(data: bytes) -> list[list[int]]:
    source = csv.reader(io.StringIO(_decode(data), newline=''), strict=True)
    try:
        check_header([col.strip() for col in next(source, [])], COLUMNS, 'Character Master CSV')
        rows = [check_columns(row, COLUMNS, source.line_num, 'Character Master CSV')
                for row in source]
    except csv.Error as exc:
        raise ValueError(f'Character Master CSV {source.line_num}行目付近: 引用符または区切り文字が不正です（{exc}）。') from exc
    if len(rows) > MAX_ROWS:
        raise ValueError(f'CSVの行数は最大{MAX_ROWS}件です。')
    # A malformed integer or duplicate ID must remain editable rather than
    # preventing the user from opening the master they want to repair.
    return [[int(value.strip()) if ASCII_INTEGER.fullmatch(value.strip()) else value.strip()
             for value in row] for row in rows]


def open_master(root: Path, path: object) -> dict:
    relative = _path(root, path, exists=True)
    source = read_bytes(root, relative, MAX_CHARACTER_MASTER_BYTES)
    rows = parse_csv(source)
    issues = []
    try:
        validate_rows(rows)
    except ValueError as exc:
        issues.append(str(exc))
    return {'path':relative, 'sha256':sha256(source), 'columns':COLUMNS,
            'rows':rows, 'count':len(rows), 'issues':issues,
            'names':display_names(root, [row[0] for row in rows if type(row[0]) is int])}


def _rust_input(rows: object, skills: set[int] | None, tactics: set[int] | None,
                check_references: bool) -> dict:
    return {'rows': rows, 'skill_ids': sorted(skills) if skills is not None else None,
            'tactics_ids': sorted(tactics) if tactics is not None else None,
            'require_skill_reference': check_references,
            'require_tactics_reference': check_references}


def inspect(root: Path, rows: object, *, check_references: bool = True) -> dict:
    skills = _read_skill_ids(root) if check_references else None
    tactics = _read_tactics_ids(root) if check_references else None
    binary = tools_core.selected_binary()
    if binary is None:
        validated = validate_rows(rows, skill_ids=skills, require_skill_reference=check_references,
                                  tactics_ids=tactics, require_tactics_reference=check_references)
    else:
        validated = tools_core.call('character.validate', _rust_input(rows, skills, tactics, check_references), binary)
    return {'valid': True, 'count': len(validated), 'skill_reference_checked': check_references and skills is not None,
            'warnings': []}


def save_master(root: Path, request: object) -> dict:
    if not isinstance(request, dict) or set(request) != {'path', 'rows', 'expected_sha256'}:
        raise ValueError('保存リクエストの形式が不正です。')
    relative = _path(root, request['path'], exists=False, writing=True)
    old_hash = request['expected_sha256']
    if old_hash is not None and (not isinstance(old_hash, str) or
                                 re.fullmatch(r'[0-9a-f]{64}', old_hash) is None):
        raise ValueError('元のファイルの検証情報が不正です。')
    skill_ids = _read_skill_ids(root)
    tactics = _read_tactics_ids(root)
    binary = tools_core.selected_binary()
    if binary is None:
        validated = validate_rows(request['rows'], skill_ids=skill_ids, require_skill_reference=True,
                                  tactics_ids=tactics, require_tactics_reference=True)
        encoded = csv_bytes(validated)
    else:
        result = tools_core.call('character.encode', _rust_input(request['rows'], skill_ids, tactics, True), binary)
        encoded = result['csv'].encode('utf-8')
    if len(encoded) > MAX_CHARACTER_MASTER_BYTES:
        raise ValueError('Character Master CSVのサイズが上限を超えています。')
    return atomic_write(root, relative, encoded, expected_hash=old_hash, overwrite=old_hash is not None)


def preview(root: Path, character_id: object) -> dict:
    """Resolve CharacterID through collection JSON before selecting a right-facing model."""
    ident = _positive_int(character_id, 'CharacterID', 0, U32-1)
    collection = f'{COLLECTION_FOLDER}/{ident}.json'
    try:
        if not safe_relative(root, collection).is_file():
            return {'kind': 'missing', 'path': collection,
                    'message': f'CharacterID {ident} のcollection JSONがありません: ./{collection}'}
        record = json.loads(read_bytes(root, collection).decode('utf-8-sig'))
    except (OSError, ValueError, RecursionError) as exc:
        return {'kind': 'missing', 'path': collection,
                'message': f'collection JSONを読み込めません: ./{collection} ({exc})'}

    # Only numeric filename components are permitted. Preserve digit strings as
    # supplied, including any zero padding; bool and float are not identifiers.
    value = record.get('charaNo') if isinstance(record, dict) else None
    if type(value) is int and value >= 0:
        value = str(value)
    if (not isinstance(value, str) or not ASCII_INTEGER.fullmatch(value) or
            len(value) > MAX_SPRITE_FILENAME_BYTES - len('mini__r.ExportJson')):
        return {'kind': 'missing', 'path': collection,
                'message': f'collection JSONのcharaNoが未設定または不正です: ./{collection}'}

    relative = f'{SPRITE_FOLDER}/mini_{value}_r.ExportJson'
    source = safe_relative(root, relative)
    if not source.is_file():
        return {'kind': 'missing', 'path': relative,
                'message': f'CharacterID {ident} (charaNo {value}) のプレビュー素材がありません: ./{relative}'}
    from . import bridge
    details = bridge.inspect_exportjson(
        safe_relative(root, relative, must_exist=True), root / 'assets')
    return {'kind': 'motion', 'path': relative, 'charaNo': value, 'armatures': details['armatures']}
