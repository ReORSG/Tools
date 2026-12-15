"""Source CSV editors for Skill, Ability, Tactics, and Offline Item masters.

Only CSV structure and explicitly defined source-domain values are validated.
Runtime protobuf conversion / battle semantic readiness is NOT inferred.
Sources: design/game/{skill_master_csv,ability_master_csv,tactics_editor_csv_codes}.md
"""
from __future__ import annotations

import csv
import io
import re
from pathlib import Path

from .extra_master_schema import (SKILL_MAIN_EFFECTS, SKILL_SUB_EFFECTS,
                                  ABILITY_EFFECTS, ABILITY_CONDITIONS)
from .storage import read_bytes, sha256, safe_relative, atomic_write
from .tactics_csv_codes import TARGETS, EFFECT_SUGGESTIONS, validate_tactics
from . import master_effect_dictionary as effect_dictionary
from . import tools_core
from .csv_diagnostics import check_header, check_columns
from .master_paths import MASTER_ROOT, LEGACY_ROOT, default_master_path, writable_master_path, OFFLINE_ITEM_KIND, OFFLINE_ITEM_PATH

SKILL_COLUMNS = ('ID', 'Name', 'Description', 'MainEffect', 'SubEffect',
                 'MainEffectLevel', 'SubEffectLevel', 'ProbabilityLevel')
ABILITY_COLUMNS = ('ID', 'Name', 'Description', 'Effect', 'Condition',
                   'EffectLevel', 'Attribute')
TACTICS_COLUMNS = ('ID', 'Name', 'Description', 'TP', 'Target', 'LimitType',
                   'Limit', 'Effect', 'EffectLevel', 'Talent')
OFFLINE_ITEM_COLUMNS = ('ID', 'Name', 'Description')
COLUMNS = {'skill': SKILL_COLUMNS, 'ability': ABILITY_COLUMNS, 'tactics': TACTICS_COLUMNS,
           OFFLINE_ITEM_KIND: OFFLINE_ITEM_COLUMNS}
DEFAULTS = {kind: default_master_path(kind) for kind in COLUMNS}
MAX_ROWS = 20000
MAX_BYTES = 8 * 1024 * 1024
U32_RESERVED = 0xFFFFFFFF
ASCII_DIGITS = re.compile(r'[0-9]+\Z')
OFFLINE_ITEM_NAMES = {1: '聖王石', 2: 'ゴールド', 3: '騎士ポイント', 4: '騎士メダル'}
SKILL_MAIN_NO_STRENGTH = frozenset({'SELF_COUNTER', 'SELF_TAUNT', 'FOLLOW_UP_FRIEND_ATTACK', 'SELF_IMMUNE_ENEMY_STATUS_SKILL', 'SELF_NULLIFY_RECEIVED_DAMAGE'})
SKILL_STATUS_MAIN = frozenset(('ENEMY_STATUS_BLIND', 'ENEMY_STATUS_DISABLE_AOE', 'ENEMY_STATUS_POISON', 'ENEMY_STATUS_SILENCE', 'ENEMY_STATUS_SLEEP'))
SKILL_SUB_STRENGTH = frozenset({'SELF_BUFF_ATK', 'SELF_BUFF_DEF', 'SELF_HEAL_HP'})
ABILITY_STRENGTH = frozenset(code for code in ABILITY_EFFECTS if '_BUFF_' in code or '_DEBUFF_' in code or code.startswith('BUFF_QUEST_') or code.endswith('_HEAL_HP'))
# These classifications explicitly use probability without a magnitude in the game specification.
SKILL_DAMAGE_MAIN = frozenset(('ALL_ENEMY_ATTACK', 'CROSS', 'CROSS_ADV_PIERCE_DIS_SLASH', 'ENEMY_ONE_ATTACK', 'ENEMY_ONE_ATTACK_CHEST_BONUS', 'FLAT_ALL_ENEMY_ATTACK', 'FLAT_CROSS', 'FLAT_ENEMY_ONE_ATTACK', 'FLAT_H_LINE', 'FLAT_RND_3', 'FLAT_RND_4', 'FLAT_RND_5', 'FLAT_V_LINE', 'FLAT_X_CROSS', 'H_LINE', 'H_LINE_ADV_PIERCE_DIS_SLASH', 'H_LINE_ADV_RANGED_DIS_STRIKE', 'H_LINE_ADV_SLASH_DIS_PIERCE', 'H_LINE_ADV_STRIKE_DIS_RANGED', 'RND_1_2', 'RND_1_4', 'RND_2_5', 'RND_2_5_RAMP', 'RND_3', 'RND_3_6', 'RND_4', 'RND_4_7', 'RND_5', 'RND_6', 'RND_7', 'V_LINE', 'V_LINE_3', 'V_LINE_ADV_PIERCE_DIS_SLASH', 'V_LINE_ADV_RANGED_DIS_STRIKE', 'V_LINE_ADV_SLASH_DIS_PIERCE', 'V_LINE_ADV_STRIKE_DIS_RANGED', 'V_LINE_CHEST_BONUS', 'X_CROSS', 'X_CROSS_ADV_RANGED_DIS_STRIKE'))
ABILITY_CHANCE = frozenset({'SELF_EVADE', 'SELF_COUNTER', 'SELF_EVADE_COUNTER', 'FOLLOW_UP_ATTACK', 'ENEMY_ONE_DAMAGE_X2', 'SELF_DAMAGE_X2', 'SELF_SURVIVE_HP1', 'COVER_FRIEND', 'SELF_TAKE_ALL_DAMAGE', 'IGNORE_ENEMY_DEF', 'IGNORE_ENEMY_TAUNT', 'IGNORE_ENEMY_EVASION', 'IGNORE_ENEMY_COUNTER', 'PRIORITIZE_PINCH_ENEMY', 'PRIORITIZE_DEF_DOWN_ENEMY'} | {code for code in ABILITY_EFFECTS if code.startswith(('ENEMY_INFLICT_', 'SELF_RESIST_'))})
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


def _integer(value: str, line: int, field: str, *, low: int = 0, high: int = U32_RESERVED - 1) -> int:
    if not ASCII_DIGITS.fullmatch(value):
        raise ValueError(f'{line}行目の{field}: 半角数字の整数が必要です。実際: {value!r}')
    number = int(value)
    if not low <= number <= high:
        raise ValueError(f'{line}行目の{field}: 期待{low}～{high}、実際: {number}')
    return number


def validate_rows(kind: object, rows: object, *, root: Path | None = None) -> dict:
    kind = _kind(kind)
    extended = {} if kind == OFFLINE_ITEM_KIND else effect_dictionary.extensions(root, kind)
    codes = extended.get("codes", {})
    columns = COLUMNS[kind]
    if not isinstance(rows, list) or len(rows) > MAX_ROWS:
        raise ValueError(f'CSVは最大{MAX_ROWS}行です。')
    used_ids: set[int | str] = set()
    validated: list[list[str]] = []
    warnings: list[str] = []
    for lineno, row in enumerate(rows, 2):
        if not isinstance(row, list) or len(row) != len(columns) or any(type(v) is not str for v in row):
            raise ValueError(f'{lineno}行目は{len(columns)}列の文字列が必要です。')
        if any('\x00' in field for field in row):
            raise ValueError(f'{lineno}行目に不正な文字があります。')
        if kind == OFFLINE_ITEM_KIND:
            if not re.fullmatch(r'[1-9][0-9]{0,9}', row[0]):
                raise ValueError(f'{lineno}行目のID: 先頭ゼロなしの正の整数が必要です。実際: {row[0]!r}')
            ident = _integer(row[0], lineno, 'ID', low=1, high=U32_RESERVED)
            if ident in OFFLINE_ITEM_NAMES and row[1] != OFFLINE_ITEM_NAMES[ident]:
                raise ValueError(f'{lineno}行目のName: ID {ident} の正式名称は {OFFLINE_ITEM_NAMES[ident]} です。')
        else:
            ident = _integer(row[0], lineno, 'ID', low=1, high=65535 if kind == 'tactics' else U32_RESERVED - 1)
        if ident in used_ids:
            raise ValueError(f'{lineno}行目のID: {ident} が前の行と重複しています。')
        used_ids.add(ident)
        if kind == 'skill':
            if row[3] not in SKILL_MAIN_EFFECTS and row[3] not in codes.get("MainEffect", ()) :
                raise ValueError(f'{lineno}行目のMainEffect: 未定義のコード {row[3]!r}。仕様定義または効果辞書に登録されたコードが必要です。')
            if row[4] and any(code not in SKILL_SUB_EFFECTS and code not in codes.get("SubEffect", ()) for code in row[4].split('+')):
                raise ValueError(f'{lineno}行目のSubEffect: 未定義のコードを含んでいます。実際: {row[4]!r}')
            # New source-master contract: 0 means "no level detected";
            # 1..8 (revive 1..4) / probability 1..5 are actual ranks.
            for index, limit in ((5, 4 if row[3] == 'FRIEND_ONE_REVIVE' else 8), (6, 8), (7, 5)):
                _integer(row[index], lineno, columns[index], high=limit)
            main, subs = row[3], row[4].split('+') if row[4] else []
            if main in SKILL_MAIN_EFFECTS and main not in SKILL_MAIN_NO_STRENGTH and not main in SKILL_STATUS_MAIN and int(row[5]) == 0:
                raise ValueError(f'{lineno}行目のMainEffectLevel: {main} の有効段階が必要です。')
            if SKILL_SUB_STRENGTH.intersection(subs) and int(row[6]) == 0:
                raise ValueError(f'{lineno}行目のSubEffectLevel: 数値効果の有効段階が必要です。')
            if 'DAMAGE_X2' in subs and (main not in SKILL_DAMAGE_MAIN or subs.count('DAMAGE_X2') != 1):
                raise ValueError(f'{lineno}行目のSubEffect: DAMAGE_X2は攻撃主効果に1件のみ指定できます。')
            if (main in SKILL_STATUS_MAIN or 'DAMAGE_X2' in subs) and int(row[7]) == 0:
                raise ValueError(f'{lineno}行目のProbabilityLevel: 有効な確率段階が必要です。')
        elif kind == 'ability':
            if row[3] not in ABILITY_EFFECTS and row[3] not in codes.get("Effect", ()):
                raise ValueError(f'{lineno}行目のEffect: 未定義のコード {row[3]!r}。仕様定義または効果辞書に登録されたコードが必要です。')
            if row[4] not in ABILITY_CONDITIONS and row[4] not in codes.get("Condition", ()):
                raise ValueError(f'{lineno}行目のCondition: 未定義のコード {row[4]!r}。仕様定義または効果辞書に登録されたコードが必要です。')
            # 0 is the missing/unspecified sentinel, rather than blank.
            level = _integer(row[5], lineno, 'EffectLevel', high=7)
            if row[3] in ABILITY_STRENGTH and level == 0:
                raise ValueError(f'{lineno}行目のEffectLevel: 数値効果の有効段階が必要です。')
            if row[3] in ('SELF_EVADE', 'SELF_COUNTER', 'SELF_EVADE_COUNTER'):
                if row[4] != 'ON_ENEMY_ATTACK':
                    raise ValueError(f'{lineno}行目: {row[3]} のConditionはON_ENEMY_ATTACKのみ有効です。')
                if not 1 <= level <= 5:
                    raise ValueError(f'{lineno}行目のEffectLevel: 被攻撃時の効果は1～5が必要です。')
            if row[3] in ABILITY_CHANCE and row[4] != 'ALWAYS' and not 1 <= level <= 5:
                raise ValueError(f'{lineno}行目のEffectLevel: 確率専用効果は1～5が必要です。')
            if row[6] != '' and row[6] not in ('0', '1', '2', '3'):
                raise ValueError(f'{lineno}行目のAttribute: 空欄または0～3の半角数字が必要です。実際: {row[6]!r}')
            # Classification acceptance does NOT guarantee valid runtime combinations.
        elif kind == 'tactics':
            warnings.extend(validate_tactics(row, lineno, extra_targets=codes.get("Target", ()),
                                                    extra_effect_kinds=extended.get("effect_kinds", {})))
        validated.append(list(row))
    return {'rows': validated, 'count': len(validated), 'warnings': warnings,
            'schema_status': 'confirmed_editor' if kind == 'tactics' else 'confirmed_source',
            'runtime_ready': False}


def parse_csv(kind: object, data: bytes) -> list[list[str]]:
    kind = _kind(kind)
    if len(data) > MAX_BYTES:
        raise ValueError('CSVが読み込み上限を超えています。')
    text = _decode(data)
    try:
        source = csv.reader(io.StringIO(text, newline=''), strict=True)
        header = next(source, [])
        check_header(header, COLUMNS[kind], f'{kind} Master CSV')
        rows = []
        for lineno, row in enumerate(source, 2):
            row = check_columns(row, COLUMNS[kind], lineno, f'{kind} Master CSV')
            rows.append(row)
            if len(rows) > MAX_ROWS:
                raise ValueError(f'CSVは最大{MAX_ROWS}行です。')
        return rows
    except csv.Error as exc:
        raise ValueError(f'{kind} Master CSV {source.line_num}行目付近: 引用符または区切り文字が不正です（{exc}）。') from exc


def csv_bytes(kind: object, rows: object, *, root: Path | None = None) -> bytes:
    validated = validate_rows(kind, rows, root=root)['rows']
    buffer = io.StringIO(newline='')
    # Keep LF record separators while quoting both CR and LF within cells.
    # csv.writer with lineterminator='\n' alone leaves a lone CR unquoted.
    record = io.StringIO(newline='')
    writer = csv.writer(record, lineterminator='\r\n')
    for row in (COLUMNS[kind], *validated):
        writer.writerow(row)
        buffer.write(record.getvalue()[:-2] + '\n')
        record.seek(0)
        record.truncate(0)
    data = buffer.getvalue().encode('utf-8')
    if len(data) > MAX_BYTES:
        raise ValueError('CSVの保存サイズが上限を超えています。')
    return data


def metadata(kind: object, *, root: Path | None = None) -> dict:
    kind = _kind(kind)
    if kind == OFFLINE_ITEM_KIND:
        return {'kind': kind, 'columns': COLUMNS[kind], 'default_path': OFFLINE_ITEM_PATH,
                'choices': {}, 'fixed_names': {str(ident): name for ident, name in OFFLINE_ITEM_NAMES.items()}, 'schema_status': 'confirmed_source', 'runtime_ready': False,
                'dictionary_rules': [], 'dictionary_sha256': None, 'custom_effect_kinds': {}}
    extended = effect_dictionary.extensions(root, kind)
    def options(field, base):
        return tuple(dict.fromkeys((*base, *sorted(extended['codes'].get(field, ())))))
    if kind == 'skill':
        choices = {'MainEffect': options('MainEffect', SKILL_MAIN_EFFECTS),
                   'SubEffect': options('SubEffect', SKILL_SUB_EFFECTS)}
    elif kind == 'ability':
        choices = {'Effect': options('Effect', ABILITY_EFFECTS),
                   'Condition': options('Condition', ABILITY_CONDITIONS),
                   'Attribute': ('', '0', '1', '2', '3')}
    else:
        choices = {'Target': options('Target', TARGETS),
                   'Effect': options('Effect', EFFECT_SUGGESTIONS),
                   'LimitType': ('', 'Time', 'Count'), 'Talent': ('0', '1'),
                   'EffectLevel': tuple(str(i) for i in range(8))}
    return {'kind': kind, 'columns': COLUMNS[kind], 'default_path': DEFAULTS[kind],
            'choices': choices,
            'schema_status': 'confirmed_editor' if kind == 'tactics' else 'confirmed_source',
            'runtime_ready': False, 'dictionary_rules': extended['rules'],
            'dictionary_sha256': extended['sha256'],
            'custom_effect_kinds': extended.get('effect_kinds', {})}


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


def _validate_editor_rows(kind: str, rows: object, root: Path | None) -> dict:
    binary = tools_core.selected_binary()
    if binary is None:
        return validate_rows(kind, rows, root=root)
    return tools_core.call('masters.validate', _editor_input(kind, rows, root), binary)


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
        checked = _validate_editor_rows(kind, rows, root)
        warnings = checked['warnings']
    except ValueError as exc:
        # An invalid input record should still be editable, so structural
        # problems block opening but field-level errors do not.
        issues = [str(exc)]
    return {**metadata(kind, root=root), 'path': relative, 'sha256': sha256(content),
            'rows': rows, 'count': len(rows), 'issues': issues, 'warnings': warnings}


def inspect(kind: object, rows: object, *, root: Path | None = None) -> dict:
    checked = _validate_editor_rows(_kind(kind), rows, root)
    return {key:value for key,value in checked.items() if key != 'rows'} | {'valid': True}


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
    binary = tools_core.selected_binary()
    if binary is None:
        content = csv_bytes(kind, request['rows'], root=root)
    else:
        result = tools_core.call('masters.encode', _editor_input(kind, request['rows'], root), binary)
        content = result['csv'].encode('utf-8')
    return atomic_write(root, relative, content, expected_hash=expected,
                        overwrite=expected is not None)
