"""Directory-backed enemy IDs and canonical speed levels for Quest editor.

Character assets are addressed by their filename ID. No enemy-master JSON is
required or consulted. Source folders are fixed and symlinks are refused.
"""
from __future__ import annotations

import os
import re
from pathlib import Path

from .scene_logic import bundled_path
from .storage import safe_relative
from .quest_item_master import load_item_master
from engines.quest.speed import speed_entries

ENEMY_DIRECTORY = 'assets/image/character/sprite'
ENEMY_FILE_RE = re.compile(r'mini_(0|[1-9][0-9]{0,9})_l\.ExportJson\Z', re.IGNORECASE)
MAX_ENEMIES = 20000


def enemy_assets(root: Path) -> dict:
    folder = safe_relative(root, ENEMY_DIRECTORY + '/.anchor').parent
    entries = []
    if folder.is_dir():
        for file in sorted(folder.iterdir(), key=lambda path: path.name.casefold()):
            if file.is_symlink():
                continue
            match = ENEMY_FILE_RE.fullmatch(file.name)
            if not match or not file.is_file() or file.stat().st_size > 32 * 1024 * 1024:
                continue
            identifier = int(match[1])
            if identifier > 4294967295:
                continue
            entries.append({'id': identifier, 'name': file.name, 'path': f'{ENEMY_DIRECTORY}/{file.name}'})
            if len(entries) > MAX_ENEMIES:
                raise ValueError('敵素材のファイル数が上限を超えています。')
    entries.sort(key=lambda item: (item['id'], item['path']))
    return {'directory': ENEMY_DIRECTORY, 'found': folder.is_dir(), 'entries': entries}


def speed_codes(root: Path) -> dict:
    """Expose the complete 33-stage mapping in the supplied character.md.

    Runtime availability does not depend on copying a Markdown file to a game
    asset directory; the enum is bundled in the application code.
    """
    binary = os.environ.get('TOOLS_CORE_BINARY')
    bundled = Path(__file__).resolve().parents[1] / bundled_path('tools-core')
    if binary or bundled.is_file():
        from rust_core.adapters.tools_core_bridge import invoke
        entries = invoke('quest.speed', {}, binary=Path(binary).expanduser() if binary else bundled)
    else:
        entries = speed_entries()
    return {'found': True, 'path': 'built-in:character.md', 'entries': entries}


def quest_references(root: Path, document: dict, quest_id: int, item_master_path: str | None = None) -> list[dict]:
    """Validate only local character sprites and item CSV, not removed masters."""
    from engines.quest.quest_core import sorted_waves, valid_quest_id, resolve_public_skill_id
    enemy_source = enemy_assets(root)
    available = {row['id'] for row in enemy_source['entries']}
    findings = []
    master_error = None
    try:
        master = load_item_master(root, item_master_path)
    except (ValueError, OSError) as exc:
        master_error = str(exc)
        master = {"found": False, "items": {}}
    items = master["items"]

    def add(severity, code, path, message):
        findings.append({'severity': severity, 'code': code, 'path': path, 'message': message})

    if not enemy_source['found']:
        add('unverified', 'ENEMY_DIRECTORY_MISSING', '/', '敵素材ディレクトリが存在しません。')
    if not master['found']:
        add('unverified', 'ITEMS_UNVERIFIED', '/', 'Offline Item CSVを確認できません。' + (master_error or ''))
    from .character_master import _read_skill_ids
    try:
        skill_ids = _read_skill_ids(root)
    except (ValueError, OSError) as exc:
        skill_ids = None
        add('unverified', 'SKILL_MASTER_INVALID', '/', str(exc))
    if skill_ids is None:
        add('unverified', 'SKILLS_UNVERIFIED', '/', 'Skill Masterを確認できません。')
    for ident, status in document.get('enemy_status', {}).items():
        if not isinstance(status, dict):
            continue
        resolved = {}
        for field in ('skill1', 'skill2'):
            value = status.get(field)
            pointer = f'/enemy_status/{ident}/{field}'
            label = f'Quest {quest_id}/EnemyID {ident}/{field}: {value!r}'
            try:
                skill_id = resolve_public_skill_id(value)
            except ValueError as error:
                add('reference_error', 'SKILL_NOT_FOUND', pointer, f'{label}: {error}')
                continue
            resolved[field] = skill_id
            if skill_id != 0 and skill_ids is not None and skill_id not in skill_ids:
                add('reference_error', 'SKILL_NOT_FOUND', pointer, f'{label}: Skill Masterに解決できません。')
        if resolved.get('skill1') and resolved.get('skill1') == resolved.get('skill2'):
            add('reference_error', 'SKILL_DUPLICATE', f'/enemy_status/{ident}/skill2',
                f'Quest {quest_id}/EnemyID {ident}/skill2: {status.get("skill2")!r}: 同一非ゼロSkill IDの重複です。')
    if master["found"] and isinstance(document.get("clear_rewards"), list):
        for index, row in enumerate(document["clear_rewards"]):
            if isinstance(row, dict) and valid_quest_id(row.get("item_id")) and str(row["item_id"]) not in items:
                add("reference_error", "REWARD_ITEM_NOT_FOUND", f"/clear_rewards/{index}/item_id", f"初回報酬ItemID {row['item_id']} がアイテムCSVに存在しません。")
    for wave_name in sorted_waves(document):
        placement = document[wave_name].get('placement', {})
        mode = placement.get('mode')
        if mode == 'fixed':
            candidates = [(str(key), entry, f'placement/slots/{key}') for key, entry in placement.get('slots', {}).items()]
        elif mode == 'auto':
            candidates = [(str(i), entry, f'placement/candidates/{i}') for i, entry in enumerate(placement.get('candidates', []))]
        else:
            continue
        for slot, enemy, pointer in candidates:
            if not isinstance(enemy, dict):
                continue
            enemy_id = enemy.get('id')
            if enemy_source['found'] and valid_quest_id(enemy_id) and enemy_id not in available:
                add('warning', 'ENEMY_ASSET_NOT_FOUND', f'/{wave_name}/{pointer}/id',
                    f'EnemyID {enemy_id} の既定プレビュー素材がありません（戦闘用IDとは独立）。')
            if master['found'] and isinstance(enemy.get('drop'), dict):
                for item_id in enemy['drop']:
                    if item_id not in items:
                        add('reference_error', 'ITEM_NOT_FOUND', f'/{wave_name}/{pointer}/drop/{item_id}',
                            f'ItemID {item_id} がアイテムCSVに存在しません。')
    return findings
