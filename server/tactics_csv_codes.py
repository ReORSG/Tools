"""Confirmed *editor CSV* notation for Tactics (not a runtime converter).

Source: design/game/tactics_editor_csv_codes.md, dated 2026-12-01.
Do not infer Proto TacticsTarget, effect_index, stage values or triggers.
"""
from __future__ import annotations

import re

TARGETS = (
    'SELF', 'PARTY_ALL', 'GUILD_ALL', 'GUILD_OTHERS', 'ENEMY_GUILD_ALL',
    'ENEMY_UNITS', 'OWN_CASTLE', 'ENEMY_CASTLE', 'ALLY_ALIVE_ALL',
    'ALLY_ALIVE_SLASH', 'ALLY_ALIVE_STRIKE', 'ALLY_ALIVE_PIERCE',
    'ALLY_ALIVE_RANGED', 'ALLY_KO_ALL', 'ALLY_KO_SLASH',
    'ALLY_KO_STRIKE', 'ALLY_KO_PIERCE', 'ALLY_KO_RANGED',
)

BUFF_PARAMETERS = (
    'ATK', 'DEF', 'ATK_DEF', 'SPEED', 'SKILL_RATE', 'MAX_TP', 'TP',
    'POINTS', 'BATTLE_SCORE', 'GUILD_SCORE', 'GUILD_BATTLE_SCORE',
    'SURPRISE_RATE', 'SURPRISE_CB_RATE', 'SURPRISE_CB_POINTS',
    'CASTLE_LV', 'KIRIBAN_CB_CAP', 'BEING_TARGETED_RATE', 'HATE',
)
CONDITION_PREFIXES = (
    'ON_ENEMY_WIPE_', 'ON_KIRIBAN_CB_', 'ON_CB_', 'ON_DEFENSE_',
    'ON_BATTLE_', 'SCALE_ATTACK_COUNT_',
)
SPECIAL_EFFECTS = (
    'BLOCK_SURPRISE', 'BLOCK_FIRST_NORMAL_ATK', 'EVADE_CHANCE',
    'RECOVER_HP', 'RECOVER_BP', 'RECOVER_TP',
    'RECOVER_BP_FIXED_20', 'RECOVER_BP_FIXED_30', 'RECOVER_BP_FIXED_40',
    'RECOVER_HP_FULL_CHANCE', 'REVIVE_CHANCE',
    'REVIVE_ALL_ON_PARTY_WIPE_CHANCE', 'RESERVE_TACTICS',
)
BASE_EFFECTS = tuple(f'{direction}_{parameter}'
                     for direction in ('BUFF', 'DEBUFF')
                     for parameter in BUFF_PARAMETERS) + SPECIAL_EFFECTS
# Suggestions only; conditional variants are validated separately.
EFFECT_SUGGESTIONS = BASE_EFFECTS + (
    'ON_DEFENSE_BUFF_ATK_DEF', 'ON_ENEMY_WIPE_RECOVER_BP',
    'ON_BATTLE_BUFF_ATK', 'ON_CB_BUFF_GUILD_SCORE',
)
CONTROL_EFFECTS = frozenset(('BLOCK_SURPRISE', 'BLOCK_FIRST_NORMAL_ATK',
                              'RESERVE_TACTICS'))
ASCII_UNSIGNED = re.compile(r'[0-9]+\Z')


def effect_kind(value: str) -> str | None:
    """Return strength, chance, control, or None for an unsupported editor code."""
    bare = value
    for prefix in CONDITION_PREFIXES:
        if bare.startswith(prefix):
            bare = bare[len(prefix):]
            break
    if bare not in BASE_EFFECTS:
        return None
    if bare.endswith('_CHANCE'):
        return 'chance'
    if bare in CONTROL_EFFECTS:
        return 'control'
    return 'strength'


def validate_limit(limit_type: str, limit: str, prefix: str = '') -> None:
    if limit_type not in ('', 'Time', 'Count'):
        raise ValueError(f'{prefix}LimitType: Time／Count／空欄が必要です。')
    if not ASCII_UNSIGNED.fullmatch(limit):
        raise ValueError(f'{prefix}Limit: 整数が必要です。実際: {limit!r}')
    value = int(limit)
    maximum = 0xFFFFFFFF // 60 if limit_type == 'Time' else 0xFFFFFFFF
    if not (1 <= value <= maximum if limit_type else value == 0):
        raise ValueError(f'{prefix}Limit: {limit_type or "未指定"} の場合は {f"1～{maximum}" if limit_type else "0"} が必要です。実際: {limit!r}')


def validate_tactics(row: list[str], line: int, *, extra_targets=(), extra_effect_kinds=None) -> list[str]:
    """Validate confirmed editor syntax; provide warnings for unknown semantics."""
    warnings: list[str] = []
    _ident, _name, description, tp, targets, limit_type, limit, effects, levels, talent = row
    if not ASCII_UNSIGNED.fullmatch(tp) or int(tp) > 100:
        raise ValueError(f'{line}行目のTP: 0～100の整数が必要です。実際: {tp!r}')
    validate_limit(limit_type, limit, f'{line}行目の')
    if talent not in ('0', '1'):
        raise ValueError(f'{line}行目のTalent: 0または1が必要です。実際: {talent!r}')
    if not targets and not effects:
        if levels != '0':
            raise ValueError(f'{line}行目のEffectLevel: 未検出時は0が必要です。実際: {levels!r}')
        if description:
            warnings.append(f'{line}行目の効果コードが未設定です。説明文の手動照合が必要です。')
        return warnings
    if not targets or not effects:
        raise ValueError(f'{line}行目のTargetとEffectは両方必要です。')
    # split('|' ) must preserve empty strings even at the beginning or end.
    ts, es, ls = targets.split('|'), effects.split('|'), levels.split('|')
    if not (len(ts) == len(es) == len(ls)):
        raise ValueError(f'{line}行目のTarget／Effect／EffectLevel: |区切りの要素数が一致しません（{len(ts)}／{len(es)}／{len(ls)}個）。')
    if len(es) > 256:
        raise ValueError(f'{line}行目のEffectは最大256件です。')
    for idx, (target, effect, level) in enumerate(zip(ts, es, ls), 1):
        if target not in TARGETS and target not in extra_targets:
            raise ValueError(f'{line}行目のTarget {idx} に未定義コードがあります: {target}')
        code_type = effect_kind(effect)
        if code_type is None:
            code_type = (extra_effect_kinds or {}).get(effect)
        if code_type is None:
            raise ValueError(f'{line}行目のEffect {idx} に未定義コードがあります: {effect}')
        if not ASCII_UNSIGNED.fullmatch(level):
            raise ValueError(f'{line}行目のEffectLevel {idx}: 半角整数（未検出は0）が必要です。実際: {level!r}')
        value = int(level)
        if value > (5 if code_type == 'chance' else 7):
            raise ValueError(f'{line}行目のEffectLevel {idx}: 期待0～{5 if code_type == "chance" else 7}、実際: {level!r}')
        if code_type == 'control' and value != 0:
            raise ValueError(f'{line}行目の制御系Effect {idx} のLevel: 0が必要です。実際: {level!r}')
        if target == 'SELF' and not any('SELF は対象' in item for item in warnings):
            warnings.append(f'{line}行目のSELF は対象が推定値ではないか確認してください。')
    # A valid string in this editor is NOT proof of valid battle semantics.
    return warnings
