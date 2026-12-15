"""Pure planning and mutation helpers for undoable bulk Drop probability edits."""
from __future__ import annotations

from dataclasses import dataclass
from decimal import Decimal
from typing import Any, Mapping

from .quest_core import (QuestError, count_from_text, percent_from_text,
                        sorted_waves, wave_enemies, valid_quest_id, u32_from_text, format_percent)

SCOPE_WAVE = "wave"
SCOPE_QUEST = "quest"


@dataclass(frozen=True)
class DropRateChange:
    wave: str
    placement: str  # fixed: primary slot; auto: candidate index as a decimal string
    enemy_id: int
    item_id: str
    action: str  # "変更" or "追加"
    old_percent: str


def plan_drop_rates(document: Mapping[str, Any], scope: str, current_wave: str,
                    item_text: str, percent_text: str, add_missing: bool,
                    count_text: str = "1") -> tuple[tuple[DropRateChange, ...], Decimal, int]:
    """Return precise edit targets, validated probability and count, without changes.

    An empty item_text means *all existing* Drop entries, never new entries.
    `add_missing` is meaningful only with an explicit ItemID and adds a new row
    to each enemy/candidate missing that item. No existing counts are modified.
    """
    if scope not in (SCOPE_WAVE, SCOPE_QUEST):
        raise QuestError("適用範囲が不正です。")
    probability = percent_from_text(percent_text)
    count = count_from_text(count_text) if add_missing else 1
    item_text = item_text.strip()
    item_id = str(u32_from_text(item_text)) if item_text else None
    if item_id == "0":
        raise QuestError("Item ID 0は無効です。")
    if add_missing and item_id is None:
        raise QuestError("新しくDropを追加する場合はItem IDを指定してください。")
    if scope == SCOPE_WAVE and current_wave not in document:
        raise QuestError("選択中のWaveがありません。")
    waves = [current_wave] if scope == SCOPE_WAVE else sorted_waves(document)
    changes: list[DropRateChange] = []
    for wave in waves:
        for placement, enemy in wave_enemies(document[wave]).items():
            if not isinstance(enemy, dict) or not valid_quest_id(enemy.get("id")):
                continue
            drops = enemy.get("drop")
            if not isinstance(drops, dict):
                raise QuestError(f"{wave} / 配置・候補{placement}: Dropの形式が不正です。")
            ids = [item_id] if item_id is not None else sorted(drops, key=int)
            for key in ids:
                existing = drops.get(key)
                if existing is None and not add_missing:
                    continue
                if existing is not None:
                    if not isinstance(existing, dict) or "probability" not in existing:
                        raise QuestError(f"{wave} / 配置・候補{placement}: Dropの確率が不正です。")
                    old_value = Decimal(str(existing["probability"]))
                    if old_value == probability:
                        continue
                    old_percent = format_percent(old_value)
                    action = "変更"
                else:
                    old_percent = "－"
                    action = "追加"
                changes.append(DropRateChange(wave, placement, enemy["id"], key, action, old_percent))
    return tuple(changes), probability, count


def apply_drop_rates(document: dict[str, Any], changes: tuple[DropRateChange, ...],
                     probability: Decimal, count: int) -> None:
    """Apply a plan to the document. One editor _change call makes one Undo unit."""
    for change in changes:
        enemy = wave_enemies(document[change.wave])[change.placement]
        drops = enemy["drop"]
        if change.action == "追加":
            drops[change.item_id] = {"probability": probability, "count": count}
        elif change.action == "変更":
            drops[change.item_id]["probability"] = probability
        else:
            raise QuestError("一括変更の操作が不正です。")
