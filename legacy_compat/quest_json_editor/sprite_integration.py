"""Read-only sprite preview integration for the Quest editor.

Sprite assets are fixed to tools/assets/image/character/sprite/mini_<ID>_l.ExportJson.
The Quest document remains independent of sprite metadata and previews.
"""
from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from typing import Any, Mapping

MAX_U32 = (1 << 32) - 1
SPRITE_RELATIVE_DIR = Path("assets") / "image" / "character" / "sprite"
SPRITE_FILENAME = "mini_{id}_l.ExportJson"
THUMBNAIL_WIDTH = 340
THUMBNAIL_HEIGHT = 260
THUMBNAIL_PADDING = 18


@dataclass(frozen=True)
class SpriteReference:
    enemy_id: int
    sprite_id: int | None
    id_source: str
    path: Path | None
    exists: bool
    message: str


def _u32(value: Any) -> bool:
    return type(value) is int and 0 <= value <= MAX_U32


def sprite_directory(editor_dir: Path) -> Path:
    """Use the fixed sibling path; editor_dir == .../tools/quest_json_editor."""
    return editor_dir.resolve().parent / SPRITE_RELATIVE_DIR


def find_sprite(sprite_dir: Path, enemy_id: int,
                enemy_catalog: Mapping[str, Any] | None = None) -> SpriteReference:
    """Use the referenced character_id when known; otherwise try the EnemyID.

    The fallback is explicitly marked, because the two ID namespaces differ.
    Files are read only and the basename is generated from validated u32 values.
    """
    if not _u32(enemy_id):
        return SpriteReference(enemy_id, None, "不正なEnemyID", None, False, "EnemyIDがu32整数ではありません")
    source = "EnemyID（マスター未確認）"
    sprite_id = enemy_id
    if enemy_catalog is not None:
        entry = enemy_catalog.get(str(enemy_id))
        if isinstance(entry, Mapping) and "character_id" in entry:
            value = entry["character_id"]
            if not _u32(value):
                return SpriteReference(enemy_id, None, "不正なCharacterID", None, False,
                                       "敵マスターのcharacter_idがu32整数ではありません")
            sprite_id = value
            source = "CharacterID（敵マスター）"
        elif entry is None:
            source = "EnemyID（敵マスターに定義なし）"
        else:
            source = "EnemyID（character_id未定義）"
    path = sprite_dir / SPRITE_FILENAME.format(id=sprite_id)
    # Fixed filename only. Symlinks in user-owned assets are not written to by this tool.
    exists = path.is_file()
    message = "見つかりました" if exists else "ExportJsonが見つかりません"
    return SpriteReference(enemy_id, sprite_id, source, path, exists, message)


def thumbnail_from_exportjson(path: Path, width: int = THUMBNAIL_WIDTH,
                              height: int = THUMBNAIL_HEIGHT):
    """Return (Pillow RGBA image, descriptive text).

    Pillow and the supplied armature renderer load only when a preview is requested;
    core Quest editing and validation require neither dependency.
    """
    if not (48 <= width <= 1024 and 48 <= height <= 1024):
        raise ValueError("プレビューのサイズが不正です")
    from sprite_viewer import (
        parse_exportjson, resolve_armature_images, pose_bounds, render_armature,
    )
    from sprite_viewer import exportjson_family
    if exportjson_family(path) != "armature":
        raise ValueError("UI形式のExportJsonは静止サムネイル対象外です。詳細ビューアーから確認してください")
    model = parse_exportjson(path)
    resolve_armature_images(model)
    if not model.sprites:
        warnings = " / ".join(model.warnings[:3])
        raise ValueError("描画できるスプライト画像がありません。参照plist/画像を確認してください。" + (" " + warnings if warnings else ""))
    movement = next((m for m in model.movements if m.name.casefold() == "wait"), model.movements[0])
    x0, y0, x1, y1 = pose_bounds(model, movement)
    span_x, span_y = max(1.0, x1 - x0), max(1.0, y1 - y0)
    scale = min((width - 2 * THUMBNAIL_PADDING) / span_x,
                (height - 2 * THUMBNAIL_PADDING) / span_y)
    image, _ = render_armature(model, movement, 0, width, height, scale,
                               ((x0 + x1) / 2, (y0 + y1) / 2),
                               hair_layer="swap", opaque_background=True)
    details = (f"アーマチュア: {model.name} / 動作: {movement.name} / "
               f"テクスチャ: {len(model.loaded_images)}枚 / 部品画像: {len(model.sprites)}件")
    if model.warnings:
        details += f" / 読込注意: {len(model.warnings)}件"
    return image, details
