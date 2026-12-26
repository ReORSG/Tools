"""Quest definition editor domain, validation and local file I/O.

All functions here are offline. No game/server APIs are called.
The structural schema provided with the tool is *not* a game runtime schema.
"""
from __future__ import annotations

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

MAX_U32 = 4_294_967_295
MAX_FILE_BYTES = 5 * 1024 * 1024  # Tool-specific security/UX limit, not a game rule.
MAX_COUNT_DIGITS = 1000  # Tool-specific DoS limit, not a game rule.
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


@dataclass(frozen=True)
class DropStatistics:
    wave_max: dict[str, int]
    quest_upper: int
    route_upper: int
    last_wave_guaranteed: int
    count_total: int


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
    if len(s) > MAX_COUNT_DIGITS:
        raise QuestError(f"個数の十進桁数はツールの上限{MAX_COUNT_DIGITS}桁以内です。")
    return int(s)


def percent_from_text(text: str) -> Decimal:
    s = text.strip().removesuffix("%").strip()
    try:
        percent = Decimal(s)
    except (InvalidOperation, ValueError):
        raise QuestError("確率は0～100の数値で指定してください。") from None
    if not percent.is_finite() or not Decimal(0) <= percent <= Decimal(100):
        raise QuestError("確率は0～100%の範囲で指定してください。")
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
        raise QuestError("確率は0～1の有限数値で、有限f32に変換できる必要があります。") from None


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
                    findings: list[Finding]) -> tuple[int, int, int]:
    """Return (potential slots, guaranteed slots, count total) for one instance."""
    add = findings.append
    if not isinstance(drops, dict):
        add(_finding("QUEST_DROP_TYPE", base + "/drop", "dropはオブジェクトで指定します。", wave=wave, slot=slot))
        return 0, 0, 0
    positive = sure = quantity = 0
    for item_key, entry in drops.items():
        ipath = base + "/drop/" + str(item_key)
        if not isinstance(item_key, str) or not CANON_U32_RE.fullmatch(item_key) or len(item_key) > 10 or int(item_key) > MAX_U32:
            add(_finding("QUEST_ITEM_KEY", ipath, "Itemキーはu32の正規10進文字列です。", wave=wave, slot=slot, item=str(item_key)))
        if not isinstance(entry, dict):
            add(_finding("QUEST_DROP_ENTRY", ipath, "Drop候補はオブジェクトです。", wave=wave, slot=slot, item=str(item_key)))
            continue
        for field in {"probability", "count"} - entry.keys():
            add(_finding("QUEST_DROP_REQUIRED", ipath + "/" + field, f"Dropの必須項目がありません: {field}", wave=wave, slot=slot, item=str(item_key)))
        for field in entry.keys() - {"probability", "count"}:
            add(_finding("QUEST_DROP_UNKNOWN", ipath + "/" + field, f"Dropの未対応項目: {field}", wave=wave, slot=slot, item=str(item_key)))
        prob = entry.get("probability")
        if type(prob) not in (int, float, Decimal):
            add(_finding("QUEST_PROB_TYPE", ipath + "/probability", "確率はJSON数値です。", wave=wave, slot=slot, item=str(item_key)))
        else:
            try:
                ensure_f32(prob)
                value = Decimal(str(prob))
                positive += int(value > 0)
                sure += int(value == 1)
            except QuestError as exc:
                add(_finding("QUEST_PROB_RANGE", ipath + "/probability", str(exc), wave=wave, slot=slot, item=str(item_key)))
        count = entry.get("count")
        if not is_int(count) or count < 1 or len(str(count)) > MAX_COUNT_DIGITS:
            add(_finding("QUEST_DROP_COUNT", ipath + "/count", f"個数は1以上、最大{MAX_COUNT_DIGITS}桁の整数です（桁数はツール制限）。", wave=wave, slot=slot, item=str(item_key)))
        else:
            quantity += count
    return positive, sure, quantity


def _validate_fixed(placement: dict[str, Any], wave: str, findings: list[Finding]) -> tuple[int, int, int]:
    add = findings.append
    slots = placement.get("slots")
    if not isinstance(slots, dict):
        add(_finding("QUEST_SLOTS_TYPE", f"/{wave}/placement/slots", "slotsはオブジェクトです。", wave=wave))
        return 0, 0, 0
    if not 1 <= len(slots) <= 9:
        add(_finding("QUEST_ENEMY_COUNT", f"/{wave}/placement/slots", "固定Waveには敵を1～9体配置してください。", wave=wave))
    occupied: dict[int, str] = {}
    pos = sure = quantity = 0
    for slot, enemy in slots.items():
        base = f"/{wave}/placement/slots/{slot}"
        if not isinstance(slot, str) or not SLOT_RE.fullmatch(slot):
            add(_finding("QUEST_SLOT_KEY", base, "基本配置は1～9の正規キーです。", wave=wave, slot=str(slot)))
            continue
        if not isinstance(enemy, dict):
            add(_finding("QUEST_ENEMY_TYPE", base, "敵設定はオブジェクトで指定します。", wave=wave, slot=slot))
            continue
        expected = {"id", "multi", "drop"}
        for field in expected - enemy.keys():
            add(_finding("QUEST_REQUIRED", base + "/" + field, f"必須フィールドがありません: {field}", wave=wave, slot=slot))
        for field in enemy.keys() - expected:
            add(_finding("QUEST_ENEMY_UNKNOWN", base + "/" + field, f"未対応の敵フィールド: {field}", wave=wave, slot=slot))
        if not valid_quest_id(enemy.get("id")):
            add(_finding("QUEST_ENEMY_ID", base + "/id", "EnemyIDは0～4294967295のJSON整数です。", wave=wave, slot=slot))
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
        p, s, q = _validate_drops(enemy.get("drop"), base, wave, slot, findings)
        pos += p
        sure += s
        quantity += q
    return pos, sure, quantity


def _validate_auto(placement: dict[str, Any], wave: str, findings: list[Finding]) -> tuple[int, int, int]:
    """Conservative bound; no invented formation algorithm or draw sequence."""
    add = findings.append
    minimum = placement.get("min_count")
    maximum = placement.get("max_count")
    if not (is_int(minimum) and is_int(maximum) and 1 <= minimum <= maximum <= 9):
        add(_finding("QUEST_AUTO_COUNT_RANGE", f"/{wave}/placement", "1 <= min_count <= max_count <= 9 のJSON整数が必要です。", wave=wave))
    candidates = placement.get("candidates")
    if not isinstance(candidates, list) or not candidates:
        add(_finding("QUEST_AUTO_CANDIDATES", f"/{wave}/placement/candidates", "candidatesは空でない配列です。", wave=wave))
        return 0, 0, 0
    per_candidate: list[tuple[int, int, int]] = []
    seen_ids: set[int] = set()
    for idx, enemy in enumerate(candidates):
        base = f"/{wave}/placement/candidates/{idx}"
        if not isinstance(enemy, dict):
            add(_finding("QUEST_ENEMY_TYPE", base, "候補はオブジェクトで指定します。", wave=wave, slot=str(idx)))
            continue
        expected = {"id", "drop"}
        for field in expected - enemy.keys():
            add(_finding("QUEST_REQUIRED", base + "/" + field, f"必須フィールドがありません: {field}", wave=wave, slot=str(idx)))
        for field in enemy.keys() - expected:
            add(_finding("QUEST_AUTO_CANDIDATE_UNKNOWN", base + "/" + field, f"自動候補の未対応フィールド: {field}", wave=wave, slot=str(idx)))
        eid = enemy.get("id")
        if not valid_quest_id(eid):
            add(_finding("QUEST_ENEMY_ID", base + "/id", "EnemyIDは0～4294967295のJSON整数です。", wave=wave, slot=str(idx)))
        elif eid in seen_ids:
            add(_finding("QUEST_AUTO_DUPLICATE_CANDIDATE", base + "/id", "同一EnemyIDの候補エントリが複数あります。許否は仕様未確定のため確認してください。", severity="warning", wave=wave, slot=str(idx)))
        if valid_quest_id(eid):
            seen_ids.add(eid)
        per_candidate.append(_validate_drops(enemy.get("drop"), base, wave, str(idx), findings))
    if not per_candidate or not is_int(maximum) or not 1 <= maximum <= 9:
        return 0, 0, 0
    # Independent draws with replacement: any candidate may be selected max_count times.
    # Worst-case bounds are informational until the official validation stage is defined.
    potential = maximum * max(row[0] for row in per_candidate)
    guaranteed = min(row[1] for row in per_candidate) * (minimum if is_int(minimum) and 1 <= minimum <= maximum else 0)
    quantity = maximum * max(row[2] for row in per_candidate)
    return potential, guaranteed, quantity


def _wave_drop_bounds(document: Any) -> tuple[dict[str, tuple[int, int, int]], list[Finding]]:
    findings: list[Finding] = []
    if not isinstance(document, dict):
        return {}, findings
    counts: dict[str, tuple[int, int, int]] = {}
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
        counts[wave_name] = (_validate_fixed(placement, wave_name, findings) if mode == "fixed"
                             else _validate_auto(placement, wave_name, findings))
    return counts, findings


def validate_quest(document: Any) -> list[Finding]:
    """Strict new placement schema (no legacy import); no allocation of auto slots."""
    if not isinstance(document, dict):
        return [_finding("QUEST_ROOT_TYPE", "/", "Questルートはオブジェクトです。")]
    findings: list[Finding] = []
    for key in document:
        if not isinstance(key, str) or not WAVE_RE.fullmatch(key):
            findings.append(_finding("QUEST_UNKNOWN_ROOT", f"/{key}", f"Questに未対応のルートキー: {key}"))
        elif len(key[4:]) > MAX_WAVE_INDEX_DIGITS:
            findings.append(_finding("QUEST_WAVE_INDEX_TOOL_LIMIT", f"/{key}", f"Wave番号は{MAX_WAVE_INDEX_DIGITS}桁以内です（ツール制限）。", wave=key))
    if not document:
        findings.append(_finding("QUEST_EMPTY", "/", "Waveが1つ以上必要です。"))
    if "wave1" not in document:
        findings.append(_finding("QUEST_WAVE1_MISSING", "/wave1", "wave1が必要です。"))
    waves = sorted_waves(document)
    # Gap semantics still TBD; don't rewrite the file or fail structural export.
    if waves and [wave_sort_key(w) for w in waves] != list(range(1, len(waves) + 1)):
        findings.append(_finding("QUEST_WAVE_GAP", "/", "Wave番号に欠番があります。欠番の許否は仕様未確定です。", severity="warning"))
    bounds, wave_findings = _wave_drop_bounds(document)
    findings.extend(wave_findings)
    potential = sum(row[0] for row in bounds.values())
    fixed_potential = sum(row[0] for w, row in bounds.items()
                          if isinstance(document[w].get("placement"), dict) and document[w]["placement"].get("mode") == "fixed")
    if fixed_potential > 4:
        findings.append(_finding("QUEST_DROP_FOUR_BOUND", "/", f"固定配置だけで最大{fixed_potential}枠となり、Questの4枠上限を超えます（ツール安全規則）。", source="static"))
    elif potential > 4:
        findings.append(_finding("QUEST_AUTO_DROP_BOUND_UNVERIFIED", "/", f"自動配置を含む最大ドロップ枠数（安全側の計算）は{potential}枠です。判定段階は未確定のため要確認です。", severity="warning", source="static"))
    if waves:
        last = waves[-1]
        sure = bounds.get(last, (0, 0, 0))[1]
        route = sum(bounds.get(w, (0, 0, 0))[0] for w in waves[:-1])
        route_fixed = sum(bounds.get(w, (0, 0, 0))[0] for w in waves[:-1]
                          if isinstance(document[w].get("placement"), dict) and document[w]["placement"].get("mode") == "fixed")
        if sure > 0 and route_fixed > 3:
            findings.append(_finding("QUEST_DROP_ROUTE_BOUND", f"/{last}", f"最終Waveの確定ドロップあり・最終Wave前の固定配置の最大ドロップ枠数{route_fixed}枠（3枠上限を超過）。", source="static", wave=last))
        elif sure > 0 and route > 3:
            findings.append(_finding("QUEST_AUTO_ROUTE_BOUND_UNVERIFIED", f"/{last}", f"最終Waveの確定ドロップあり・最終Wave前（自動配置を含む）の最大ドロップ枠数{route}枠。成立条件の検証方法は未確定です。", severity="warning", source="static", wave=last))
    return findings


def drop_statistics(document: Any) -> DropStatistics:
    bounds, _ = _wave_drop_bounds(document)
    names = sorted_waves(document) if isinstance(document, dict) else []
    return DropStatistics({w: bounds.get(w, (0, 0, 0))[0] for w in names},
                          sum(row[0] for row in bounds.values()),
                          sum(bounds.get(w, (0, 0, 0))[0] for w in names[:-1]),
                          bounds.get(names[-1], (0, 0, 0))[1] if names else 0,
                          sum(row[2] for row in bounds.values()))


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


def validate_references(document: dict[str, Any], quest_id: int,
                        catalogs: Mapping[str, dict[str, Any] | None]) -> list[Finding]:
    findings: list[Finding] = []
    enemies = catalogs.get("enemies")
    items = catalogs.get("items")
    rewards = catalogs.get("quest_rewards")
    if enemies is None:
        findings.append(_finding("ENEMIES_UNVERIFIED", "/", "敵マスター未取込：EnemyID参照未検証です。", "unverified", "references"))
    if items is None:
        findings.append(_finding("ITEMS_UNVERIFIED", "/", "Itemマスター未取込：Drop ItemID参照未検証です。", "unverified", "references"))
    if rewards is None:
        findings.append(_finding("REWARDS_UNVERIFIED", "/", "固定報酬（別JSON）は未取込です。", "unverified", "references"))
    for wave_name in sorted_waves(document):
        for slot, enemy, pointer in _enemies_for_wave(document[wave_name]):
            if not isinstance(enemy, dict):
                continue
            eid = enemy.get("id")
            if enemies is not None and valid_quest_id(eid) and str(eid) not in enemies:
                findings.append(_finding("ENEMY_NOT_FOUND", f"/{wave_name}/{pointer}/id", f"EnemyID {eid} が敵マスターに存在しません。", "reference_error", "references", wave_name, slot))
            drops = enemy.get("drop")
            if items is not None and isinstance(drops, dict):
                for item in drops:
                    if item not in items:
                        findings.append(_finding("ITEM_NOT_FOUND", f"/{wave_name}/{pointer}/drop/{item}", f"ItemID {item} がItemマスターに存在しません。", "reference_error", "references", wave_name, slot, str(item)))
    if rewards is not None:
        reward_list = rewards.get(str(quest_id))
        if reward_list is None:
            findings.append(_finding("REWARD_NOT_DEFINED", f"/quest_rewards/{quest_id}", "このQuestIDの固定報酬定義がありません。固定報酬なしとは断定しません。", "warning", "references"))
        elif isinstance(reward_list, list):
            for ix, row in enumerate(reward_list):
                if not isinstance(row, dict) or not valid_quest_id(row.get("item_id")) or not is_int(row.get("count")) or row["count"] < 1:
                    findings.append(_finding("REWARD_INVALID", f"/quest_rewards/{quest_id}/{ix}", "固定報酬行のitem_id/countが不正です。", "reference_error", "references"))
                elif items is not None and str(row["item_id"]) not in items:
                    findings.append(_finding("REWARD_ITEM_NOT_FOUND", f"/quest_rewards/{quest_id}/{ix}", f"固定報酬ItemID {row['item_id']} がItemマスターに存在しません。", "reference_error", "references"))
        else:
            findings.append(_finding("REWARD_INVALID_TYPE", f"/quest_rewards/{quest_id}", "このQuestIDの固定報酬は配列ではありません。", "reference_error", "references"))
    return findings


def validate_catalog(catalog: Any, kind: str) -> dict[str, Any]:
    if not isinstance(catalog, dict) or kind not in catalog or not isinstance(catalog[kind], dict):
        raise QuestError(f"{kind}キーを持つJSONオブジェクトを指定してください。")
    entries = catalog[kind]
    for key in entries:
        if not CANON_U32_RE.fullmatch(key) or len(key) > 10 or int(key) > MAX_U32:
            raise QuestError(f"{kind}のキーは正規u32である必要があります: {key}")
    if kind in ("enemies", "items"):
        for key, value in entries.items():
            if not isinstance(value, dict):
                raise QuestError(f"{kind}[{key}] はJSONオブジェクトである必要があります。")
    return entries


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
        return result

    result: dict[str, Any] = {}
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
    # Emit Decimal values as JSON numbers without float conversion.
    def emit(value: Any, level: int) -> str:
        if isinstance(value, dict):
            if not value:
                return "{}"
            pairs = [" " * (2 * (level + 1)) + json.dumps(k, ensure_ascii=False) + ": " + emit(v, level + 1)
                     for k, v in value.items()]
            return "{\n" + ",\n".join(pairs) + "\n" + " " * (2 * level) + "}"
        if isinstance(value, list):
            if not value:
                return "[]"
            # Keep small multi arrays readable; candidate arrays use separate lines.
            if all(is_int(v) for v in value):
                return json.dumps(value, ensure_ascii=False)
            return "[\n" + ",\n".join(" " * (2 * (level + 1)) + emit(v, level + 1) for v in value) + "\n" + " " * (2 * level) + "]"
        if isinstance(value, Decimal):
            return format_decimal(value)
        return json.dumps(value, ensure_ascii=False, allow_nan=False)

    encoded = (emit(result, 0) + "\n").encode("utf-8")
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
                  f'{json.dumps(str(source_path) if source_path else None)},"source_sha256":'
                  f'{json.dumps(source_hash)},"document":')
        data = (header + raw_document + "}\n").encode("utf-8")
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
    return {"wave1": empty_fixed_wave()}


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
        return {str(i): v for i, v in enumerate(placement.get("candidates", []))}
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
