"""Editable description -> editor-CSV code rules for Skill, Ability and Tactics.

The built-in GAS-compatible classifiers remain the fallback.  User rules have
priority only when their complete (normalized) description matches.
Custom codes are *editor CSV tokens*, NOT proof of runtime engine support.
"""
from __future__ import annotations

from engines.json_encoding import compact_json_bytes

import json
import re
import unicodedata
from pathlib import Path

from .storage import atomic_write, read_bytes, safe_relative, sha256

FILE = 'out/config/master_effect_dictionary.json'
KINDS = ('skill', 'ability', 'tactics')
FIELDS = {
    'skill': ('MainEffect', 'SubEffect', 'MainEffectLevel', 'SubEffectLevel', 'ProbabilityLevel'),
    'ability': ('Effect', 'Condition', 'EffectLevel'),
    'tactics': ('Target', 'LimitType', 'Limit', 'Effect', 'EffectLevel', 'Talent'),
}
TOKENS = frozenset(('{power}', '{power2}', '{probability}'))
CODE = re.compile(r'[A-Z][A-Z0-9_]*\Z')
UNSIGNED = re.compile(r'[0-9]+\Z')
HAS_TOKEN = re.compile(r'\{[^{}]*\}')
HASH = re.compile(r'[0-9a-f]{64}\Z')
MAX_RULES = 500
MAX_FILE = 1024 * 1024


def normalize(text: str) -> str:
    return ''.join(unicodedata.normalize('NFKC', text).split()).replace('〜', '~').replace('～', '~')


def _kind(value: object) -> str:
    if value not in KINDS:
        raise ValueError('辞書のマスター種別が不正です。')
    return value


def _empty() -> dict:
    return {'version': 1, 'rules': {kind: [] for kind in KINDS}}


def _field(value: object, *, maxlen: int = 180) -> str:
    if type(value) is not str or len(value) > maxlen or any(ch in value for ch in '\x00\r\n'):
        raise ValueError('辞書の入力は改行を含まない文字列にしてください。')
    return value


def _parts(raw: str, sep: str, *, empty_ok: bool = False) -> list[str]:
    parts = raw.split(sep)
    if (not empty_ok and any(not part for part in parts)) or len(parts) > 64:
        raise ValueError('効果コードの区切り形式が不正です。')
    for part in parts:
        if part and (not CODE.fullmatch(part) or part == 'UNKNOWN'):
            raise ValueError('効果コードは英大文字・数字・アンダースコアで指定してください。')
    return parts


def _level(raw: str, *, maximum: int, allow_multi: bool = False) -> None:
    parts = raw.split('|') if allow_multi else [raw]
    if not 1 <= len(parts) <= 64:
        raise ValueError('段階値の指定数が不正です。')
    for part in parts:
        if part in TOKENS:
            # {power} may be 1-7; {probability} is always 1-5.
            if maximum < 7 and part != '{probability}':
                raise ValueError('確率段階に強度段階は使用できません。')
        elif not UNSIGNED.fullmatch(part) or int(part) > maximum:
            raise ValueError(f'段階値は0～{maximum}または対応する変数です。')


def _validate_rule(kind: str, value: object) -> dict:
    if type(value) is not dict or set(value) != {'phrase', 'values', 'level_kind'}:
        raise ValueError('辞書の項目には説明文・生成値・段階種別が必要です。')
    phrase = _field(value['phrase'], maxlen=400).strip()
    if not phrase or len(normalize(phrase)) > 400:
        raise ValueError('効果説明文を入力してください。')
    # A user is allowed to write literal braces only for known placeholders.
    if any(token not in TOKENS for token in HAS_TOKEN.findall(phrase)):
        raise ValueError('説明文の変数は{power}・{power2}・{probability}のみです。')
    if ('{' in phrase or '}' in phrase) and len(HAS_TOKEN.sub('', phrase).replace('{','').replace('}','')) != len(HAS_TOKEN.sub('', phrase)):
        raise ValueError('説明文の変数指定が不正です。')
    vals = value['values']
    if type(vals) is not dict or set(vals) != set(FIELDS[kind]):
        raise ValueError('辞書の生成列がマスターCSVの列定義と一致しません。')
    vals = {field: _field(vals[field], maxlen=512).strip() for field in FIELDS[kind]}
    if kind == 'skill':
        _parts(vals['MainEffect'], '+')
        _parts(vals['SubEffect'], '+', empty_ok=True)
        for field, maximum in (('MainEffectLevel', 8), ('SubEffectLevel', 8), ('ProbabilityLevel', 5)):
            _level(vals[field], maximum=maximum)
        if vals['MainEffect'] == 'FRIEND_ONE_REVIVE' and vals['MainEffectLevel'] not in ('0','1','2','3','4'):
            # We cannot ensure the placeholder describes HP levels, so require fixed 0-4.
            raise ValueError('蘇生の主効果段階は0～4を指定してください。')
    elif kind == 'ability':
        _parts(vals['Effect'], '|')
        _parts(vals['Condition'], '|')
        if '|' in vals['Effect'] or '|' in vals['Condition']:
            raise ValueError('Abilityの効果・条件は1件ずつ指定してください。')
        _level(vals['EffectLevel'], maximum=7)
    else:
        targets = _parts(vals['Target'], '|')
        effects = _parts(vals['Effect'], '|')
        levels = vals['EffectLevel'].split('|')
        if not (len(targets) == len(effects) == len(levels)):
            raise ValueError('TacticsのTarget・Effect・EffectLevelは要素数を揃えてください。')
        if vals['LimitType'] not in ('', 'Time', 'Count'):
            raise ValueError('LimitTypeは空欄・Time・Countです。')
        from .tactics_csv_codes import validate_limit
        validate_limit(vals['LimitType'], vals['Limit'])
        _level(vals['EffectLevel'], maximum=7, allow_multi=True)
        if vals['Talent'] not in ('0', '1'):
            raise ValueError('Talentは0または1です。')
        kinds = value['level_kind'].split('|') if type(value['level_kind']) is str else []
        if len(kinds) != len(effects) or any(part not in ('strength','chance','control') for part in kinds):
            raise ValueError('Tacticsの段階種別は効果ごとにstrength／chance／controlを|区切りで指定してください。')
        for level, level_type in zip(levels, kinds):
            if level_type == 'control' and level != '0':
                raise ValueError('制御系の段階値は0にしてください。')
            if level_type == 'chance':
                _level(level, maximum=5)
    # A variable in an output must be captured by the description pattern.
    for token in TOKENS:
        if any(token in output for output in vals.values()) and token not in phrase:
            raise ValueError('生成列の変数が効果説明文に存在しません。')
    level_kind = value['level_kind']
    if kind != 'tactics' and level_kind != 'strength':
        raise ValueError('段階種別はTacticsでのみ変更できます。')
    # Normalization can change characters but cannot execute rules: the UI
    # substitutes escaped literal segments, never evaluates a user regex.
    return {'phrase': phrase, 'values': vals, 'level_kind': level_kind}


def validated_rules(kind: object, rules: object) -> list[dict]:
    kind = _kind(kind)
    if type(rules) is not list or len(rules) > MAX_RULES:
        raise ValueError(f'辞書は1マスターにつき最大{MAX_RULES}件です。')
    seen: set[str] = set()
    result = []
    for rule in rules:
        item = _validate_rule(kind, rule)
        canonical = normalize(item['phrase'])
        if canonical in seen:
            raise ValueError('同じ説明文の辞書項目が重複しています。')
        seen.add(canonical)
        result.append(item)
    if kind == 'tactics':
        from .tactics_csv_codes import effect_kind
        kinds_by_code = {}
        for item in result:
            for code, kind_of_level in zip(item['values']['Effect'].split('|'), item['level_kind'].split('|')):
                known = effect_kind(code)
                if known is not None and known != kind_of_level:
                    raise ValueError('既存Tactics効果の段階種別は変更できません。')
                previous = kinds_by_code.setdefault(code, kind_of_level)
                if previous != kind_of_level:
                    raise ValueError('同じTactics効果に異なる段階種別が設定されています。')
    return result


def _load(root: Path) -> tuple[dict, str | None]:
    path = safe_relative(root, FILE)
    if not path.is_file():
        return _empty(), None
    data = read_bytes(root, FILE, MAX_FILE)
    try:
        doc = json.loads(data.decode('utf-8'))
    except (UnicodeDecodeError, json.JSONDecodeError) as exc:
        raise ValueError('効果辞書JSONの内容が不正です。') from exc
    if type(doc) is not dict or set(doc) != {'version', 'rules'} or doc['version'] != 1 or type(doc['rules']) is not dict or set(doc['rules']) != set(KINDS):
        raise ValueError('効果辞書JSONの形式が不正です。')
    # Old no-limit rules used a blank cell. This is the same unambiguous
    # sentinel; normalize in memory only, without changing the original file.
    for rule in doc['rules'].get('tactics', []):
        if isinstance(rule, dict) and isinstance(rule.get('values'), dict):
            vals = rule['values']
            if vals.get('LimitType') == '' and vals.get('Limit') == '':
                vals['Limit'] = '0'
    doc['rules'] = {kind: validated_rules(kind, doc['rules'][kind]) for kind in KINDS}
    return doc, sha256(data)


def inspect(root: Path, kind: object) -> dict:
    kind = _kind(kind)
    doc, revision = _load(root)
    return {'kind': kind, 'rules': doc['rules'][kind], 'sha256': revision,
            'path': FILE, 'max_rules': MAX_RULES}


def save(root: Path, kind: object, rules: object, expected_sha256: object) -> dict:
    kind = _kind(kind)
    cleaned = validated_rules(kind, rules)
    if expected_sha256 is not None and (type(expected_sha256) is not str or not HASH.fullmatch(expected_sha256)):
        raise ValueError('辞書の更新チェック値が不正です。')
    doc, current = _load(root)
    if current != expected_sha256:
        raise ValueError('辞書が外部で更新されています。再読込してください。')
    doc['rules'][kind] = cleaned
    content = compact_json_bytes(doc)
    if len(content) > MAX_FILE:
        raise ValueError('辞書のサイズが上限を超えています。')
    outcome = atomic_write(root, FILE, content, expected_hash=current, overwrite=current is not None)
    return {**outcome, 'kind':kind, 'rules':cleaned}


def extensions(root: Path | None, kind: str) -> dict:
    """Additional CSV code choices; does not change built-in semantics."""
    if root is None:
        return {'rules':[], 'sha256':None, 'codes':{}}
    meta = inspect(root, kind)
    code_fields = ('MainEffect', 'SubEffect') if kind == 'skill' else ('Effect','Condition') if kind == 'ability' else ('Target','Effect')
    codes: dict[str,set[str]] = {key:set() for key in code_fields}
    effect_kinds: dict[str,str] = {}
    for rule in meta['rules']:
        values = rule['values']
        for field in code_fields:
            for code in values[field].split('+' if field == 'SubEffect' else '|'):
                if code: codes[field].add(code)
        if kind == 'tactics':
            from .tactics_csv_codes import effect_kind
            for code, kind_of_level in zip(values['Effect'].split('|'), rule['level_kind'].split('|')):
                known = effect_kind(code)
                if known is not None and known != kind_of_level:
                    raise ValueError('既存Tactics効果の段階種別は変更できません。')
                if code in effect_kinds and effect_kinds[code] != kind_of_level:
                    raise ValueError('同じTactics効果コードに異なる段階種別が設定されています。')
                effect_kinds[code] = kind_of_level
    return {'rules':meta['rules'], 'sha256':meta['sha256'],
            'codes':codes, 'effect_kinds':effect_kinds}
