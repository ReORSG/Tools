"""Quest definition editor domain, validation and local file I/O.

All functions here are offline. No game/server APIs are called.
The structural schema provided with the tool is *not* a game runtime schema.
"""
from __future__ import annotations

from engines.json_encoding import compact_json_text

import copy
import difflib
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import struct
import tempfile
from dataclasses import dataclass
from decimal import Decimal, InvalidOperation
from datetime import datetime, timezone
from typing import Any, Mapping

from .speed import MAX_SPEED_LEVEL, is_speed_level

MAX_U32 = 4_294_967_295
MAX_FILE_BYTES = 5 * 1024 * 1024  # Tool-specific security/UX limit, not a game rule.
MAX_AMOUNT = 2**53 - 1
MAX_COUNT_DIGITS = len(str(MAX_AMOUNT))
MAX_WAVE_INDEX_DIGITS = 18  # Tool-specific safe indexing bound, not a game rule.
MAX_UNDO = 100
BOARD_ROWS = ((9, 8, 7), (6, 5, 4), (3, 2, 1))
WAVE_RE = re.compile(r"wave([1-9][0-9]*)\Z")
CANON_U32_RE = re.compile(r"(?:0|[1-9][0-9]*)\Z")
SLOT_RE = re.compile(r"[1-9]\Z")
QUEST_FILE_RE = re.compile(r"(0|[1-9][0-9]*)\.json\Z")
DEFAULT_HOME = Path.home() / ".quest_json_editor"


class QuestError(Exception):
    """Error which is safe to show to the editor user."""


class DuplicateKeyError(QuestError):
    pass


class ConflictError(QuestError):
    pass


@dataclass(frozen=True)
class Finding:
    severity: str
    code: str
    path: str
    message: str
    wave: str = ""
    slot: str = ""
    item: str = ""
    source: str = "structure"


def is_int(value: Any) -> bool:
    return type(value) is int


def u32_from_text(text: str) -> int:
    s = text.strip()
    if not CANON_U32_RE.fullmatch(s) or len(s) > 10:
        raise QuestError("IDは先頭ゼロ・符号のないu32の10進整数で指定してください。")
    value = int(s)
    if value > MAX_U32:
        raise QuestError(f"IDは0～{MAX_U32}の範囲です。")
    return value


def count_from_text(text: str) -> int:
    s = text.strip()
    if not CANON_U32_RE.fullmatch(s) or s == "0":
        raise QuestError("個数は1以上の正整数で指定してください。")
    if len(s) > MAX_COUNT_DIGITS or int(s) > MAX_AMOUNT:
        raise QuestError(f"個数は1～{MAX_AMOUNT}の整数です。")
    return int(s)


def percent_from_text(text: str) -> Decimal:
    s = text.strip().removesuffix("%").strip()
    try:
        percent = Decimal(s)
    except (InvalidOperation, ValueError):
        raise QuestError("重みは0～100の数値で指定してください。") from None
    if not percent.is_finite() or not Decimal(0) <= percent <= Decimal(100):
        raise QuestError("重みは0～100%の範囲で指定してください。")
    probability = percent / Decimal(100)
    ensure_f32(probability)
    return probability


def ensure_f32(value: Decimal | int | float) -> float:
    try:
        d = Decimal(str(value)) if not isinstance(value, Decimal) else value
        if not d.is_finite() or not Decimal(0) <= d <= Decimal(1):
            raise ValueError("範囲外")
        result = struct.unpack("!f", struct.pack("!f", float(d)))[0]
        if not math.isfinite(result) or (d > 0 and result == 0):
            raise ValueError("f32で表現不可")
        return result
    except (ValueError, OverflowError, struct.error, InvalidOperation):
        raise QuestError("重みは0～1の有限数値で、有限f32に変換できる必要があります。") from None


def format_decimal(value: Decimal | float | int) -> str:
    d = Decimal(str(value)) if not isinstance(value, Decimal) else value
    if not d.is_finite():
        raise QuestError("非有限のJSON数値は出力できません。")
    text = format(d, "f")
    if "." in text:
        text = text.rstrip("0").rstrip(".")
    return "0" if text in ("-0", "", "-0.0") else text


def format_percent(value: Decimal | float | int) -> str:
    return format_decimal(Decimal(str(value)) * Decimal(100))


def _object_pairs_no_duplicates(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    result: dict[str, Any] = {}
    for key, value in pairs:
        if key in result:
            raise DuplicateKeyError(f"JSONオブジェクトのキーが重複しています: {key!r}")
        result[key] = value
    return result


def _reject_constant(const: str) -> Any:
    raise QuestError(f"JSONで非有限数値は使用できません: {const}")


def parse_json_bytes(raw: bytes) -> Any:
    if len(raw) > MAX_FILE_BYTES:
        raise QuestError(f"ファイルが{MAX_FILE_BYTES // (1024 * 1024)}MiBを超えています（ツール上限）。")
    try:
        content = raw.decode("utf-8-sig")
    except UnicodeDecodeError as exc:
        raise QuestError(f"UTF-8として読み取れません: {exc}") from None
    try:
        return json.loads(content, object_pairs_hook=_object_pairs_no_duplicates,
                          parse_float=Decimal, parse_int=int, parse_constant=_reject_constant)
    except json.JSONDecodeError as exc:
        raise QuestError(f"JSON構文エラー（{exc.lineno}行 {exc.colno}列）: {exc.msg}") from None
    except ValueError as exc:
        raise QuestError(f"数値のパースエラー: {exc}") from None


def load_json_file(path: Path) -> tuple[Any, bytes]:
    try:
        if path.stat().st_size > MAX_FILE_BYTES:
            raise QuestError("ファイルがツール上限の5MiBを超えています。")
        with path.open("rb") as f:
            raw = f.read(MAX_FILE_BYTES + 1)
    except OSError as exc:
        raise QuestError(f"読込に失敗しました: {exc}") from exc
    return parse_json_bytes(raw), raw


def valid_quest_id(value: Any) -> bool:
    return is_int(value) and 0 <= value <= MAX_U32


def wave_sort_key(name: str) -> int:
    match = WAVE_RE.fullmatch(name)
    if not match:
        return 0
    digits = match.group(1)
    return int(digits) if len(digits) <= MAX_WAVE_INDEX_DIGITS else 10 ** MAX_WAVE_INDEX_DIGITS


def sorted_waves(document: Mapping[str, Any]) -> list[str]:
    # Lexicographic comparison by digit length is a safe exact numeric ordering.
    return sorted((k for k in document if WAVE_RE.fullmatch(k)),
                  key=lambda k: (len(k[4:]), k[4:]))


def _finding(code: str, path: str, message: str, severity: str = "error",
             source: str = "structure", wave: str = "", slot: str = "", item: str = "") -> Finding:
    return Finding(severity, code, path, message, wave, slot, item, source)


def _validate_drops(drops: Any, base: str, wave: str, slot: str,
                    findings: list[Finding]) -> bool:
    """Validate each candidate and return whether a positive f32 weight exists."""
    add = findings.append
    if not isinstance(drops, dict):
        add(_finding("QUEST_DROP_TYPE", base + "/drop", "dropはオブジェクトで指定します。", wave=wave, slot=slot))
        return False
    positive = False
    for item_key, entry in drops.items():
        ipath = base + "/drop/" + str(item_key)
        if not isinstance(item_key, str) or not CANON_U32_RE.fullmatch(item_key) or len(item_key) > 10 or not 1 <= int(item_key) <= MAX_U32:
            add(_finding("QUEST_ITEM_KEY", ipath, "Itemキーは1～4294967295の正規10進文字列です。", wave=wave, slot=slot, item=str(item_key)))
        if not isinstance(entry, dict):
            add(_finding("QUEST_DROP_ENTRY", ipath, "Drop候補はオブジェクトです。", wave=wave, slot=slot, item=str(item_key)))
            continue
        for field in {"probability", "count"} - entry.keys():
            add(_finding("QUEST_DROP_REQUIRED", ipath + "/" + field, f"Dropの必須項目がありません: {field}", wave=wave, slot=slot, item=str(item_key)))
        for field in entry.keys() - {"probability", "count"}:
            add(_finding("QUEST_DROP_UNKNOWN", ipath + "/" + field, f"Dropの未対応項目: {field}", wave=wave, slot=slot, item=str(item_key)))
        prob = entry.get("probability")
        if type(prob) not in (int, float, Decimal):
            add(_finding("QUEST_PROB_TYPE", ipath + "/probability", "重みはJSON数値です。", wave=wave, slot=slot, item=str(item_key)))
        else:
            try:
                value = ensure_f32(prob)
                positive = positive or value > 0
            except QuestError as exc:
                add(_finding("QUEST_PROB_RANGE", ipath + "/probability", str(exc), wave=wave, slot=slot, item=str(item_key)))
        count = entry.get("count")
        if not is_int(count) or not 1 <= count <= MAX_AMOUNT:
            add(_finding("QUEST_DROP_COUNT", ipath + "/count", f"個数は1～{MAX_AMOUNT}の整数です。", wave=wave, slot=slot, item=str(item_key)))
    return positive


def _validate_fixed(placement: dict[str, Any], wave: str, findings: list[Finding]) -> None:
    add = findings.append
    slots = placement.get("slots")
    if not isinstance(slots, dict):
        add(_finding("QUEST_SLOTS_TYPE", f"/{wave}/placement/slots", "slotsはオブジェクトです。", wave=wave))
        return
    if not 1 <= len(slots) <= 9:
        add(_finding("QUEST_ENEMY_COUNT", f"/{wave}/placement/slots", "固定Waveには敵を1～9体配置してください。", wave=wave))
    occupied: dict[int, str] = {}
    for slot, enemy in slots.items():
        base = f"/{wave}/placement/slots/{slot}"
        if not isinstance(slot, str) or not SLOT_RE.fullmatch(slot):
            add(_finding("QUEST_SLOT_KEY", base, "基本配置は1～9の正規キーです。", wave=wave, slot=str(slot)))
            continue
        if not isinstance(enemy, dict):
            add(_finding("QUEST_ENEMY_TYPE", base, "敵設定はオブジェクトで指定します。", wave=wave, slot=slot))
            continue
        expected = {"id", "multi", "drop", "bosstype"}
        for field in expected - enemy.keys():
            add(_finding("QUEST_REQUIRED", base + "/" + field, f"必須フィールドがありません: {field}", wave=wave, slot=slot))
        for field in enemy.keys() - expected:
            add(_finding("QUEST_ENEMY_UNKNOWN", base + "/" + field, f"未対応の敵フィールド: {field}", wave=wave, slot=slot))
        if not valid_quest_id(enemy.get("id")):
            add(_finding("QUEST_ENEMY_ID", base + "/id", "EnemyIDは0～4294967295のJSON整数です。", wave=wave, slot=slot))
        if "bosstype" in enemy and not (is_int(enemy["bosstype"]) and 0 <= enemy["bosstype"] <= 3):
            add(_finding("QUEST_BOSSTYPE", base + "/bosstype", "bosstypeは0～3の整数です。", wave=wave))
        base_slot = int(slot)
        extras: list[int] = []
        multi = enemy.get("multi")
        if not isinstance(multi, list):
            add(_finding("QUEST_MULTI_TYPE", base + "/multi", "multiは整数の配列です。", wave=wave, slot=slot))
        else:
            if len(multi) > 8:
                add(_finding("QUEST_MULTI_COUNT", base + "/multi", "multiは最大8マスです。", wave=wave, slot=slot))
            seen: set[int] = {base_slot}
            for idx, val in enumerate(multi):
                p = base + f"/multi/{idx}"
                if not is_int(val) or not 1 <= val <= 9:
                    add(_finding("QUEST_MULTI_VALUE", p, "追加占有は1～9の整数です。", wave=wave, slot=slot))
                elif val in seen:
                    add(_finding("QUEST_MULTI_DUPLICATE", p, "追加占有の重複または基本配置の再指定です。", wave=wave, slot=slot))
                else:
                    seen.add(val)
                    extras.append(val)
        for n in [base_slot, *extras]:
            if n in occupied:
                add(_finding("QUEST_SLOT_OCCUPIED", base + "/multi", f"配置{n}は配置{occupied[n]}の敵と競合します。", wave=wave, slot=slot))
            else:
                occupied[n] = slot
        positive = _validate_drops(enemy.get("drop"), base, wave, slot, findings)
        if is_int(enemy.get("bosstype")) and enemy["bosstype"] >= 1 and not positive:
            add(_finding("QUEST_BOSS_DROP_REQUIRED", base + "/drop", "bosstype>=1は正の重みを持つDrop候補が1件以上必要です。", wave=wave, slot=slot))


def _validate_auto(placement: dict[str, Any], wave: str, findings: list[Finding]) -> None:
    """Validate every candidate, including those not selected at runtime."""
    add = findings.append
    minimum = placement.get("min_count")
    maximum = placement.get("max_count")
    if not (is_int(minimum) and is_int(maximum) and 1 <= minimum <= maximum <= 9):
        add(_finding("QUEST_AUTO_COUNT_RANGE", f"/{wave}/placement", "1 <= min_count <= max_count <= 9 のJSON整数が必要です。", wave=wave))
    candidates = placement.get("candidates")
    if not isinstance(candidates, list) or not candidates:
        add(_finding("QUEST_AUTO_CANDIDATES", f"/{wave}/placement/candidates", "candidatesは空でない配列です。", wave=wave))
        return
    for idx, enemy in enumerate(candidates):
        base = f"/{wave}/placement/candidates/{idx}"
        if not isinstance(enemy, dict):
            add(_finding("QUEST_ENEMY_TYPE", base, "候補はオブジェクトで指定します。", wave=wave, slot=str(idx)))
            continue
        expected = {"id", "drop", "bosstype"}
        for field in expected - enemy.keys():
            add(_finding("QUEST_REQUIRED", base + "/" + field, f"必須フィールドがありません: {field}", wave=wave, slot=str(idx)))
        for field in enemy.keys() - expected:
            add(_finding("QUEST_AUTO_CANDIDATE_UNKNOWN", base + "/" + field, f"自動候補の未対応フィールド: {field}", wave=wave, slot=str(idx)))
        if "bosstype" in enemy and not (is_int(enemy["bosstype"]) and 0 <= enemy["bosstype"] <= 3):
            add(_finding("QUEST_BOSSTYPE", base + "/bosstype", "bosstypeは0～3の整数です。", wave=wave))
        eid = enemy.get("id")
        if not valid_quest_id(eid):
            add(_finding("QUEST_ENEMY_ID", base + "/id", "EnemyIDは0～4294967295のJSON整数です。", wave=wave, slot=str(idx)))
        positive = _validate_drops(enemy.get("drop"), base, wave, str(idx), findings)
        if is_int(enemy.get("bosstype")) and enemy["bosstype"] >= 1 and not positive:
            add(_finding("QUEST_BOSS_DROP_REQUIRED", base + "/drop", "bosstype>=1は正の重みを持つDrop候補が1件以上必要です。", wave=wave, slot=str(idx)))


def _validate_waves(document: Any) -> list[Finding]:
    findings: list[Finding] = []
    if not isinstance(document, dict):
        return findings
    for wave_name in sorted_waves(document):
        wave = document[wave_name]
        if not isinstance(wave, dict):
            findings.append(_finding("QUEST_WAVE_TYPE", f"/{wave_name}", "Waveはオブジェクトで指定します。", wave=wave_name))
            continue
        if set(wave) != {"placement"}:
            for field in {"placement"} - set(wave):
                findings.append(_finding("QUEST_REQUIRED", f"/{wave_name}/{field}", f"Waveの必須フィールドがありません: {field}", wave=wave_name))
            for field in set(wave) - {"placement"}:
                findings.append(_finding("QUEST_WAVE_UNKNOWN", f"/{wave_name}/{field}", f"Wave直下に未対応のフィールド: {field}（旧形式は非対応）", wave=wave_name))
        placement = wave.get("placement")
        if not isinstance(placement, dict):
            findings.append(_finding("QUEST_PLACEMENT_TYPE", f"/{wave_name}/placement", "placementはオブジェクトです。", wave=wave_name))
            continue
        mode = placement.get("mode")
        if mode == "fixed":
            expected = {"mode", "slots"}
        elif mode == "auto":
            expected = {"mode", "min_count", "max_count", "candidates"}
        else:
            findings.append(_finding("QUEST_PLACEMENT_MODE", f"/{wave_name}/placement/mode", "modeはfixedまたはautoです。", wave=wave_name))
            continue
        for field in expected - placement.keys():
            findings.append(_finding("QUEST_REQUIRED", f"/{wave_name}/placement/{field}", f"必須フィールドがありません: {field}", wave=wave_name))
        for field in placement.keys() - expected:
            findings.append(_finding("QUEST_PLACEMENT_UNKNOWN", f"/{wave_name}/placement/{field}", f"モード{mode}に未対応のフィールド: {field}", wave=wave_name))
        (_validate_fixed if mode == "fixed" else _validate_auto)(placement, wave_name, findings)
    return findings


# Fixed Quest enemy status schema. These are editable fields, not optional notes.
ENEMY_STATUS_FIELDS = (
    "attribute", "hp", "attack", "defense", "speed", "skill1", "skill2", "gold", "objecttype", "animationeffect"
)
ENEMY_STATUS_LABELS = {
    "attribute": "属性", "hp": "HP", "attack": "攻撃", "defense": "防御",
    "speed": "速度", "skill1": "スキル1", "skill2": "スキル2", "gold": "Gold", "objecttype": "objecttype", "animationeffect": "animationeffect",
}


def resolve_public_skill_id(value: Any) -> int:
    """Resolve only canonical ASCII decimal editing values at the public boundary."""
    if type(value) is str and len(value) <= 10 and CANON_U32_RE.fullmatch(value):
        value = int(value)
    if type(value) is not int or not 0 <= value < MAX_U32:
        raise ValueError("0または1～4294967294の整数・正規ASCII十進文字列を指定してください。名称・説明文は明示的なID選択が必要です。")
    return value


def _status_identifier(value: Any) -> bool:
    """Do not invent game-specific enum values until their contract is supplied."""
    return ((type(value) is str and bool(value.strip())) or
            (is_int(value) and 0 <= value <= MAX_U32))


def _status_stat_number(value: Any) -> bool:
    """Accept finite non-negative numeric values without guessing game units."""
    if type(value) not in (int, float, Decimal):
        return False
    try:
        number = Decimal(str(value))
        return (number.is_finite() and number >= 0 and
                math.isfinite(struct.unpack("!f", struct.pack("!f", float(number)))[0]))
    except (ValueError, InvalidOperation, OverflowError, struct.error):
        return False


def _validate_enemy_status(document: Mapping[str, Any]) -> list[Finding]:
    """Require all ten fixed enemy status fields.

    No status values are silently synthesized: an incomplete new enemy remains
    editable but fails validated export until the user fills every field.
    """
    findings: list[Finding] = []
    statuses = document.get("enemy_status")
    if not isinstance(statuses, dict):
        return [_finding("QUEST_STATUS_REQUIRED", "/enemy_status",
                         "enemy_statusは敵IDごとの辞書として必須です。")]
    if len(statuses) > 10000:
        findings.append(_finding("QUEST_STATUS_LIMIT", "/enemy_status", "敵ステータスは最大10000件です（ツール制限）。"))
    for key, status in statuses.items():
        base = f"/enemy_status/{key}"
        if (not isinstance(key, str) or not CANON_U32_RE.fullmatch(key)
                or len(key) > 10 or int(key) > MAX_U32):
            findings.append(_finding("QUEST_STATUS_ID", base,
                                     "敵ステータスのキーは0～4294967295の正規10進文字列です。"))
        if not isinstance(status, dict):
            findings.append(_finding("QUEST_STATUS_TYPE", base, "敵ステータスはオブジェクトです。"))
            continue
        for field in ENEMY_STATUS_FIELDS:
            field_path = base + "/" + field
            if field not in status or status[field] is None or (type(status[field]) is str and not status[field].strip()):
                findings.append(_finding("QUEST_STATUS_MISSING_FIELD", field_path,
                                         f"{ENEMY_STATUS_LABELS[field]}は必須です。値を入力してください。"))
                continue
            value = status[field]
            if field == "objecttype":
                if not is_int(value) or not 0 <= value <= 2:
                    findings.append(_finding("QUEST_OBJECTTYPE", field_path, "objecttypeは0～2の整数です。未分類・未採用分類は保存できません。"))
            elif field == "animationeffect":
                if not (is_int(value) and -2**31 <= value <= 2**31-1):
                    findings.append(_finding("QUEST_ANIMATIONEFFECT", field_path, "animationeffectはi32整数です。"))
            elif field == "gold":
                if not is_int(value) or not 0 <= value <= MAX_U32:
                    findings.append(_finding("QUEST_GOLD_VALUE", field_path,
                                             "Goldは1体あたり0～4294967295の整数で指定してください。"))
            elif field == "attribute":
                if type(value) is not int or value not in (0, 1, 2, 3):
                    findings.append(_finding("QUEST_ATTRIBUTE_VALUE", field_path,
                                             "属性は斬(0)・突(1)・打(2)・遠(3)のいずれかで指定してください。"))
            elif field == "speed":
                if not is_speed_level(value):
                    findings.append(_finding("QUEST_SPEED_VALUE", field_path,
                                             f"速度はSS9(0)～F-({MAX_SPEED_LEVEL})の整数レベルで指定してください。"))
            elif field in ("hp", "attack", "defense"):
                if not _status_stat_number(value):
                    findings.append(_finding("QUEST_STATUS_NUMBER", field_path,
                                             f"{ENEMY_STATUS_LABELS[field]}は0以上の有限数値で入力してください。"))
            elif not _status_identifier(value):
                findings.append(_finding("QUEST_STATUS_IDENTIFIER", field_path,
                                         f"{ENEMY_STATUS_LABELS[field]}は空でない文字列または非負整数で指定してください。"))
        if is_int(status.get("skill1")) and status["skill1"] != 0 and status["skill1"] == status.get("skill2"):
            findings.append(_finding("QUEST_SKILL_DUPLICATE", base + "/skill2", "Skill1とSkill2に同一の非ゼロIDを指定できません。"))
        for extra in set(status).difference(ENEMY_STATUS_FIELDS):
            findings.append(_finding("QUEST_STATUS_UNKNOWN_FIELD", base + "/" + str(extra),
                                     f"固定ステータスに含まれない項目です: {extra}"))
    for wave in sorted_waves(document):
        item = document[wave]
        if not isinstance(item, dict):
            continue
        for slot, enemy in wave_enemies(item).items():
            if isinstance(enemy, dict) and valid_quest_id(enemy.get("id")):
                identifier = str(enemy["id"])
                if identifier not in statuses:
                    findings.append(_finding("QUEST_STATUS_REFERENCE",
                        f"/{wave}/placement/{'slots' if wave_mode(item) == 'fixed' else 'candidates'}/{slot}/id",
                        f"Enemy ID {identifier} のenemy_status定義がありません。", wave=wave, slot=slot))
    return findings


def validate_clear_rewards(rows: Any) -> list[Finding]:
    if type(rows) is not list:
        return [_finding("QUEST_CLEAR_REWARDS", "/clear_rewards", "clear_rewardsは必須配列です。報酬なしは[]を指定してください。")]
    findings = []
    for index, row in enumerate(rows):
        path = f"/clear_rewards/{index}"
        if type(row) is not dict or set(row) != {"item_id", "count"}:
            findings.append(_finding("QUEST_CLEAR_REWARD_KEYS", path, "初回報酬はitem_idとcountの2キーのみ必要です。"))
            continue
        if not is_int(row["item_id"]) or not 1 <= row["item_id"] <= MAX_U32:
            findings.append(_finding("QUEST_CLEAR_REWARD_ITEM", path + "/item_id", "Item IDは1～4294967295のJSON整数です。"))
        if not is_int(row["count"]) or not 1 <= row["count"] <= MAX_AMOUNT:
            findings.append(_finding("QUEST_CLEAR_REWARD_COUNT", path + "/count", f"個数は1～{MAX_AMOUNT}のJSON整数です。"))
    return findings


def validate_quest(document: Any) -> list[Finding]:
    """Strict new placement schema (no legacy import); no allocation of auto slots."""
    if not isinstance(document, dict):
        return [_finding("QUEST_ROOT_TYPE", "/", "Questルートはオブジェクトです。")]
    findings: list[Finding] = _validate_enemy_status(document)
    findings.extend(validate_clear_rewards(document.get("clear_rewards")))
    for key in document:
        if key in ("enemy_status", "clear_rewards"):
            continue
        if not isinstance(key, str) or not WAVE_RE.fullmatch(key):
            findings.append(_finding("QUEST_UNKNOWN_ROOT", f"/{key}", f"Questに未対応のルートキー: {key}"))
        elif len(key[4:]) > MAX_WAVE_INDEX_DIGITS:
            findings.append(_finding("QUEST_WAVE_INDEX_TOOL_LIMIT", f"/{key}", f"Wave番号は{MAX_WAVE_INDEX_DIGITS}桁以内です（ツール制限）。", wave=key))
    if not document:
        findings.append(_finding("QUEST_EMPTY", "/", "Waveが1つ以上必要です。"))
    if "wave1" not in document:
        findings.append(_finding("QUEST_WAVE1_MISSING", "/wave1", "wave1が必要です。"))
    waves = sorted_waves(document)
    if waves and [wave_sort_key(w) for w in waves] != list(range(1, len(waves) + 1)):
        findings.append(_finding("QUEST_WAVE_GAP", "/", "Wave番号はwave1から欠番なしで指定してください。"))
    findings.extend(_validate_waves(document))
    # Count primary placements, not occupied cells. Never modify candidates.
    if not any(f.severity == "error" for f in findings):
        statuses = document['enemy_status']
        for wave in waves:
            p = document[wave]['placement']
            enemies = p['slots'].values() if p['mode'] == 'fixed' else p['candidates']
            bosses = sum(e['bosstype'] > 0 for e in enemies)
            if (p['mode'] == 'fixed' and bosses > 1) or (p['mode'] == 'auto' and bosses and p['max_count'] > 1):
                findings.append(_finding("QUEST_BOSS_COUNT", f"/{wave}/placement", "Boss count must be at most one per Wave", wave=wave))
            chests = sum(statuses[str(e['id'])]['objecttype'] in (1, 2) for e in enemies)
            if (p['mode'] == 'fixed' and chests > 1) or (p['mode'] == 'auto' and chests and p['max_count'] > 1):
                findings.append(_finding("QUEST_CHEST_COUNT", f"/{wave}/placement", "宝箱は固定配置で主配置1体以下、自動配置で宝箱候補がある場合はmax_count=1です。", wave=wave))
    if not any(f.severity == "error" for f in findings):
        try:
            validate_reward_capacity(document)
        except QuestError as exc:
            findings.append(_finding("QUEST_REWARD_CAPACITY", "/", str(exc)))
    return findings


def validate_reward_capacity(document: Mapping[str, Any]) -> None:
    """Static upper bound in Quest specification; no runtime party/balance assumptions.

    Call after structure and reward row validation. Multi-cell enemies count once.
    """
    totals: dict[int, int] = {}
    max_drop: dict[int, int] = {}
    def add(item, count):
        totals[item] = totals.get(item, 0) + count
    for row in document["clear_rewards"]:
        add(row['item_id'], row['count'])
    statuses = document['enemy_status']
    for wave in sorted_waves(document):
        placement = document[wave]['placement']
        enemies = list(placement['slots'].values()) if placement['mode'] == 'fixed' else placement['candidates']
        gold = [statuses[str(enemy['id'])]['gold'] for enemy in enemies]
        add(2, sum(gold) if placement['mode'] == 'fixed' else placement['max_count'] * max(gold, default=0))
        for enemy in enemies:
            for item, drop in enemy['drop'].items():
                if drop['probability'] > 0:
                    ident = int(item)
                    max_drop[ident] = max(max_drop.get(ident, 0), drop['count'])
    for item, count in max_drop.items():
        add(item, 4 * count)
    for item, count in totals.items():
        if count > MAX_AMOUNT:
            raise QuestError(f'Item ID {item}: 報酬上界 {count} が最大値 {MAX_AMOUNT} を超えています。')


def _enemies_for_wave(wave: Any) -> list[tuple[str, Any, str]]:
    """(display slot/index, enemy, JSON pointer) for fixed and auto."""
    if not isinstance(wave, dict):
        return []
    placement = wave.get("placement")
    if not isinstance(placement, dict):
        return []
    if placement.get("mode") == "fixed" and isinstance(placement.get("slots"), dict):
        return [(str(slot), e, f"placement/slots/{slot}") for slot, e in placement["slots"].items()]
    if placement.get("mode") == "auto" and isinstance(placement.get("candidates"), list):
        return [(str(i), e, f"placement/candidates/{i}") for i, e in enumerate(placement["candidates"])]
    return []


def integer_field_entries(document: Any):
    """Yield integer-typed fields before lossy conversion to browser Numbers."""
    if not isinstance(document, dict):
        return
    rows = document.get('clear_rewards')
    if isinstance(rows, list):
        for index, row in enumerate(rows):
            if isinstance(row, dict) and 'item_id' in row:
                yield f'/clear_rewards/{index}/item_id', row, 'item_id'
    statuses = document.get('enemy_status')
    if isinstance(statuses, dict):
        for ident, status in statuses.items():
            if isinstance(status, dict):
                for key in ('attribute', 'speed', 'gold', 'skill1', 'skill2', 'objecttype', 'animationeffect'):
                    if key in status:
                        yield f'/enemy_status/{ident}/{key}', status, key
    for wave in sorted_waves(document):
        row = document[wave]
        placement = row.get('placement') if isinstance(row, dict) else None
        if isinstance(placement, dict):
            for key in ('min_count', 'max_count'):
                if key in placement:
                    yield f'/{wave}/placement/{key}', placement, key
        for _, enemy, pointer in _enemies_for_wave(row):
            if not isinstance(enemy, dict):
                continue
            for key in ('id', 'bosstype'):
                if key in enemy:
                    yield f'/{wave}/{pointer}/{key}', enemy, key
            multi = enemy.get('multi')
            if isinstance(multi, list):
                for idx in range(len(multi)):
                    yield f'/{wave}/{pointer}/multi/{idx}', multi, idx


def invalid_reward_count_entries(document: Any):
    """Identify invalid original JSON counts before loss of precision at the JS boundary."""
    if not isinstance(document, dict):
        return
    rows = document.get('clear_rewards')
    if isinstance(rows, list):
        for index, row in enumerate(rows):
            if isinstance(row, dict) and 'count' in row and (not is_int(row['count']) or not 1 <= row['count'] <= MAX_AMOUNT):
                yield f'/clear_rewards/{index}/count', row
    for wave in sorted_waves(document):
        for _, enemy, pointer in _enemies_for_wave(document[wave]):
            if not isinstance(enemy, dict) or not isinstance(enemy.get('drop'), dict):
                continue
            for item, entry in enemy['drop'].items():
                if isinstance(entry, dict) and 'count' in entry and (
                    not is_int(entry['count']) or not 1 <= entry['count'] <= MAX_AMOUNT
                ):
                    yield f'/{wave}/{pointer}/drop/{item}/count', entry


def _sorted_numeric_items(obj: Mapping[str, Any]) -> list[tuple[str, Any]]:
    return sorted(obj.items(), key=lambda pair: int(pair[0]))


def serialize_quest(document: dict[str, Any], validate: bool = True) -> bytes:
    if validate:
        errors = [f for f in validate_quest(document) if f.severity == "error"]
        if errors:
            raise QuestError(f"書出し不可：{errors[0].message}（ほか{len(errors)-1}件）")

    def normalized_drop(drops: Mapping[str, Any]) -> dict[str, Any]:
        return {key: {"probability": entry["probability"], "count": entry["count"]}
                for key, entry in _sorted_numeric_items(drops)}

    def normalized_enemy(enemy: Mapping[str, Any], fixed: bool) -> dict[str, Any]:
        result = {"id": enemy["id"]}
        if fixed:
            result["multi"] = sorted(enemy["multi"])
        result["drop"] = normalized_drop(enemy["drop"])
        if "bosstype" in enemy:
            result["bosstype"] = enemy["bosstype"]
        return result

    result = document
    if validate:
        statuses = document.get("enemy_status")
        result: dict[str, Any] = {"clear_rewards": document["clear_rewards"]}
        # Even when validating an incomplete document for display, do not silently
        # migrate the old root format or fabricate missing EnemyID definitions.
        if isinstance(statuses, dict):
            result["enemy_status"] = {
                enemy_id: {name: value[name] for name in ENEMY_STATUS_FIELDS if name in value}
                for enemy_id, value in sorted(statuses.items(), key=lambda item: (
                    0, int(item[0])) if isinstance(item[0], str)
                    and CANON_U32_RE.fullmatch(item[0]) and len(item[0]) <= 10
                    else (1, str(item[0])))
                if isinstance(value, dict)
            }
        for wave_name in sorted_waves(document):
            p = document[wave_name]["placement"]
            if p["mode"] == "fixed":
                placement = {"mode": "fixed", "slots": {
                    slot: normalized_enemy(enemy, True)
                    for slot, enemy in _sorted_numeric_items(p["slots"])}}
            else:
                placement = {"mode": "auto", "min_count": p["min_count"],
                             "max_count": p["max_count"],
                             "candidates": [normalized_enemy(enemy, False) for enemy in p["candidates"]]}
            result[wave_name] = {"placement": placement}
    # Compact JSON, while emitting Decimal numbers without float conversion.
    def emit(value: Any) -> str:
        if isinstance(value, dict):
            return "{" + ",".join(compact_json_text(k) + ":" + emit(v)
                                  for k, v in value.items()) + "}"
        if isinstance(value, list):
            return "[" + ",".join(emit(v) for v in value) + "]"
        if isinstance(value, Decimal):
            return format_decimal(value)
        return compact_json_text(value)

    encoded = emit(result if validate else document).encode("utf-8")
    if validate and [f for f in validate_quest(parse_json_bytes(encoded)) if f.severity == "error"]:
        raise QuestError("書出し前の再検証に失敗しました。")
    return encoded


def diff_text(old: bytes | None, new: bytes, old_name: str = "保存前", new_name: str = "編集中") -> str:
    a = old.decode("utf-8", errors="replace").splitlines(keepends=True) if old is not None else []
    b = new.decode("utf-8", errors="replace").splitlines(keepends=True)
    return "".join(difflib.unified_diff(a, b, fromfile=old_name, tofile=new_name)) or "変更はありません。\n"


def file_sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def safe_quest_dir(workspace: Path) -> Path:
    """Never follow a quest directory symlink beyond the user-selected repository root."""
    root = workspace.resolve(strict=True)
    if not root.is_dir():
        raise QuestError("ワークスペースはフォルダーを指定してください。")
    quest_dir = root / "quest"
    # Resolve each existing parent before mkdir, to reject out-of-root links.
    for p in (quest_dir,):
        if p.exists() or p.is_symlink():
            rp = p.resolve(strict=True)
            if not rp.is_relative_to(root) or not rp.is_dir():
                raise QuestError("選択フォルダー外へのリンク・非ディレクトリを検出しました。")
        else:
            p.mkdir()
    resolved = quest_dir.resolve(strict=True)
    if not resolved.is_relative_to(root):
        raise QuestError("保存ディレクトリがワークスペース外を指しています。")
    return resolved


def quest_output_path(workspace: Path, quest_id: int) -> Path:
    if not valid_quest_id(quest_id):
        raise QuestError("QuestIDが不正です。")
    folder = safe_quest_dir(workspace)
    target = folder / f"{quest_id}.json"
    if target.is_symlink():
        raise QuestError("シンボリックリンクのQuestファイルは上書きできません。")
    return target


def list_quests(workspace: Path) -> list[tuple[int, Path, float]]:
    folder = safe_quest_dir(workspace)
    items: list[tuple[int, Path, float]] = []
    for p in folder.iterdir():
        m = QUEST_FILE_RE.fullmatch(p.name)
        if not m or p.is_symlink() or not p.is_file():
            continue
        if len(m.group(1)) > 10:
            continue
        n = int(m.group(1))
        if n <= MAX_U32:
            items.append((n, p, p.stat().st_mtime))
    return sorted(items)


class LocalStore:
    def __init__(self, home: Path = DEFAULT_HOME):
        self.home = home
        self.home.mkdir(parents=True, exist_ok=True)

    def _safe_home_file(self, subdir: str, name: str) -> Path:
        folder = self.home / subdir
        folder.mkdir(parents=True, exist_ok=True)
        if folder.is_symlink() or not folder.resolve().is_relative_to(self.home.resolve()):
            raise QuestError("エディター用データの保存先を確認してください。")
        return folder / name

    def draft_path(self, workspace: Path | None, quest_id: int) -> Path:
        prefix = str(workspace.resolve()) if workspace is not None else "no-workspace"
        digest = hashlib.sha256(prefix.encode("utf-8")).hexdigest()[:16]
        return self._safe_home_file("drafts", f"{digest}-{quest_id}.draft.json")

    def save_draft(self, workspace: Path | None, quest_id: int, document: dict[str, Any],
                   source_path: Path | None, source_hash: str | None) -> Path:
        path = self.draft_path(workspace, quest_id)
        # Incomplete working models (such as empty waves) are intentionally permitted here.
        raw_document = serialize_quest(document, validate=False).decode("utf-8")
        header = (f'{{"draft_version":1,"quest_id":{quest_id},"source_path":'
                  f'{compact_json_text(str(source_path) if source_path else None)},"source_sha256":'
                  f'{compact_json_text(source_hash)},"document":')
        data = (header + raw_document + "}").encode("utf-8")
        self._atomic_replace(path, data)
        return path

    def load_draft(self, workspace: Path | None, quest_id: int) -> tuple[dict[str, Any], str | None]:
        path = self.draft_path(workspace, quest_id)
        obj, _ = load_json_file(path)
        if not isinstance(obj, dict) or obj.get("draft_version") != 1 or obj.get("quest_id") != quest_id or not isinstance(obj.get("document"), dict):
            raise QuestError("下書きの形式が不正です。")
        return obj["document"], obj.get("source_sha256")

    def discard_draft(self, workspace: Path | None, quest_id: int) -> None:
        try:
            self.draft_path(workspace, quest_id).unlink(missing_ok=True)
        except OSError:
            pass

    def backup(self, target: Path, content: bytes) -> Path:
        folderid = hashlib.sha256(str(target.absolute()).encode("utf-8")).hexdigest()[:20]
        folder = self.home / "backups" / folderid
        folder.mkdir(parents=True, exist_ok=True)
        if not folder.resolve().is_relative_to(self.home.resolve()):
            raise QuestError("バックアップ先が無効です。")
        stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
        path = folder / f"{target.stem}-{stamp}-{file_sha256(content)[:10]}.json"
        with path.open("xb") as f:
            f.write(content)
            f.flush()
            os.fsync(f.fileno())
        return path

    def backup_files(self, target: Path) -> list[Path]:
        folderid = hashlib.sha256(str(target.absolute()).encode("utf-8")).hexdigest()[:20]
        folder = self.home / "backups" / folderid
        if not folder.is_dir():
            return []
        return sorted((p for p in folder.glob("*.json") if p.is_file() and not p.is_symlink()), reverse=True)

    @staticmethod
    def _atomic_replace(target: Path, content: bytes) -> None:
        fd, tmp_name = tempfile.mkstemp(prefix=".quest-editor-", suffix=".tmp", dir=target.parent)
        try:
            with os.fdopen(fd, "wb") as f:
                f.write(content)
                f.flush()
                os.fsync(f.fileno())
            if Path(tmp_name).read_bytes() != content:
                raise QuestError("一時ファイルの読戻しが一致しません。")
            os.replace(tmp_name, target)
            try:
                if hasattr(os, "O_DIRECTORY"):
                    dirfd = os.open(str(target.parent), os.O_RDONLY | os.O_DIRECTORY)
                    try:
                        os.fsync(dirfd)
                    finally:
                        os.close(dirfd)
            except OSError:
                pass
        finally:
            try:
                Path(tmp_name).unlink(missing_ok=True)
            except OSError:
                pass

    def save_quest(self, workspace: Path, quest_id: int, document: dict[str, Any],
                   expected_sha256: str | None) -> tuple[Path, str, Path | None]:
        content = serialize_quest(document, validate=True)
        target = quest_output_path(workspace, quest_id)
        before = None
        if target.exists():
            if not target.is_file():
                raise QuestError("出力先は通常ファイルではありません。")
            if target.stat().st_size > MAX_FILE_BYTES:
                raise QuestError("既存ファイルがツール上限の5MiBを超えています。元ファイルは保持します。")
            before = target.read_bytes()
        actual_hash = file_sha256(before) if before is not None else None
        if actual_hash != expected_sha256:
            raise ConflictError("保存先が読込時から変更されたか、同じIDのファイルが既にあります。")
        backup_path = self.backup(target, before) if before is not None else None
        # Final readback parse/validation of temp content occurs before replacement.
        if any(f.severity == "error" for f in validate_quest(parse_json_bytes(content))):
            raise QuestError("保存直前の再検証に失敗しました。")
        self._atomic_replace(target, content)
        return target, file_sha256(content), backup_path


def empty_fixed_wave() -> dict[str, Any]:
    return {"placement": {"mode": "fixed", "slots": {}}}


def empty_auto_wave() -> dict[str, Any]:
    return {"placement": {"mode": "auto", "min_count": 1, "max_count": 1, "candidates": []}}


def empty_quest() -> dict[str, Any]:
    return {"clear_rewards": [], "enemy_status": {}, "wave1": empty_fixed_wave()}


def wave_mode(wave: Mapping[str, Any]) -> str:
    placement = wave.get("placement", {})
    return placement.get("mode", "") if isinstance(placement, dict) else ""


def wave_enemies(wave: Mapping[str, Any]) -> dict[str, Any]:
    placement = wave.get("placement", {})
    if not isinstance(placement, dict):
        return {}
    if placement.get("mode") == "fixed":
        return placement.get("slots", {}) if isinstance(placement.get("slots"), dict) else {}
    if placement.get("mode") == "auto":
        return {str(i): v for i, v in enumerate(placement["candidates"])} if isinstance(placement.get("candidates"), list) else {}
    return {}


def occupied_slots(wave: dict[str, Any]) -> dict[int, str]:
    if wave_mode(wave) != "fixed":
        return {}
    result: dict[int, str] = {}
    for base, enemy in wave_enemies(wave).items():
        if isinstance(enemy, dict):
            try:
                slots = [int(base), *enemy.get("multi", [])]
            except (TypeError, ValueError):
                continue
            for slot in slots:
                if is_int(slot) and 1 <= slot <= 9:
                    result.setdefault(slot, base)
    return result


def reorder_wave_keys(wave_order: list[str], source_index: int,
                      insertion_index: int) -> tuple[list[str], int]:
    """Move one Wave before an insertion boundary (0..len).

    The boundary is measured *before* removing the dragged row. The returned
    index is the selected row's position in the new zero-based Wave order.
    The input is not modified. This is UI ordering, not an auto-placement rule.
    """
    count = len(wave_order)
    if (not 0 <= source_index < count or
            not 0 <= insertion_index <= count):
        raise ValueError("Waveの移動元または移動先が範囲外です。")
    reordered = list(wave_order)
    moved = reordered.pop(source_index)
    final_index = insertion_index - (1 if insertion_index > source_index else 0)
    reordered.insert(final_index, moved)
    return reordered, final_index


def reindex_waves(document: dict[str, Any], wave_order: list[str]) -> dict[str, Any]:
    return {f"wave{i}": copy.deepcopy(document[w]) for i, w in enumerate(wave_order, 1)}
