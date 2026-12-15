"""Index character sprite IDs from the fixed local ExportJson directory.

The filename identifies a *character/sprite* ID, not necessarily an EnemyID.
No ExportJson payload is parsed and no image is loaded while indexing.
"""
from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
import re
from typing import Any, Mapping

from quest_core import MAX_U32, QuestError, valid_quest_id

SPRITE_NAME_RE = re.compile(r"mini_(0|[1-9][0-9]*)_l\.ExportJson\Z")
MAX_SPRITE_FILES = 200_000  # Tool-only safety limit; not a game restriction.


@dataclass(frozen=True)
class SpriteCatalogRow:
    sprite_id: int
    enemy_id: int | None
    source: str
    path: Path


def scan_sprite_catalog(directory: Path,
                        enemy_catalog: Mapping[str, Any] | None = None) -> tuple[SpriteCatalogRow, ...]:
    """List canonical mini_<u32>_l.ExportJson files and optional master matches.

    Entries with an enemy ID are grounded in `enemies[EnemyID].character_id`.
    Unmatched rows intentionally have no enemy ID; users must explicitly choose
    whether to use the sprite ID as an unverified EnemyID in the editor UI.
    """
    if not directory.is_dir():
        return ()
    by_character: dict[int, list[int]] = {}
    if enemy_catalog is not None:
        for enemy_key, record in enemy_catalog.items():
            if not isinstance(enemy_key, str) or not isinstance(record, Mapping):
                continue
            if not re.fullmatch(r"(?:0|[1-9][0-9]*)", enemy_key) or len(enemy_key) > 10:
                continue
            enemy_id = int(enemy_key)
            character_id = record.get("character_id")
            if valid_quest_id(enemy_id) and valid_quest_id(character_id):
                by_character.setdefault(character_id, []).append(enemy_id)
    rows: list[SpriteCatalogRow] = []
    try:
        files_seen = 0
        for path in directory.iterdir():
            files_seen += 1
            if files_seen > MAX_SPRITE_FILES:
                raise QuestError(f"スプライトフォルダーのエントリが{MAX_SPRITE_FILES}件を超えています（ツール制限）。")
            match = SPRITE_NAME_RE.fullmatch(path.name)
            if not match or len(match.group(1)) > 10 or path.is_symlink() or not path.is_file():
                continue
            sprite_id = int(match.group(1))
            if sprite_id > MAX_U32:
                continue
            linked = sorted(by_character.get(sprite_id, ()))
            if linked:
                rows.extend(SpriteCatalogRow(sprite_id, enemy_id, "敵マスター照合済み", path)
                            for enemy_id in linked)
            else:
                rows.append(SpriteCatalogRow(sprite_id, None, "EnemyID未照合", path))
    except OSError as exc:
        raise QuestError(f"スプライト一覧を読み取れません: {exc}") from exc
    return tuple(sorted(rows, key=lambda r: (r.sprite_id, -1 if r.enemy_id is None else r.enemy_id)))
