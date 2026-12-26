"""Directory-backed enemy IDs and canonical speed levels for Quest editor.

Character assets are addressed by their filename ID. No enemy-master JSON is
required or consulted. Source folders are fixed and symlinks are refused.
"""
from __future__ import annotations

from pathlib import Path

from . import tools_core
from .storage import safe_relative
from .quest_item_master import load_item_master

ENEMY_DIRECTORY = 'assets/image/character/sprite'
MAX_ENEMIES = 20000


def enemy_assets(root: Path) -> dict:
    folder = safe_relative(root, ENEMY_DIRECTORY + '/.anchor').parent
    found = folder.is_dir()
    files = []
    if found:
        for file in folder.iterdir():
            if file.is_symlink() or not file.is_file():
                continue
            files.append({'name': file.name, 'size': file.stat().st_size,
                          'is_file': True, 'is_symlink': False})
    return tools_core.call('quest.enemy_catalog', {'files': files, 'found': found})


def speed_codes(root: Path) -> dict:
    """Expose the complete 33-stage mapping in the supplied character.md.

    Runtime availability does not depend on copying a Markdown file to a game
    asset directory; the enum is bundled in the application code.
    """
    entries = tools_core.call('quest.speed', {})
    return {'found': True, 'path': 'built-in:character.md', 'entries': entries}


def quest_references(root: Path, document: dict, quest_id: int, item_master_path: str | None = None) -> list[dict]:
    """Validate only local character sprites and item CSV, not removed masters."""
    enemy_source = enemy_assets(root)
    diagnostics = []
    try:
        master = load_item_master(root, item_master_path)
    except (ValueError, OSError) as exc:
        master = {'found': False, 'items': {}}
        diagnostics.append({'severity': 'unverified', 'code': 'ITEMS_UNVERIFIED', 'path': '/', 'message': str(exc)})
    from .character_master import _read_skill_ids
    try:
        skill_ids = _read_skill_ids(root)
    except (ValueError, OSError) as exc:
        skill_ids = None
        diagnostics.append({'severity': 'unverified', 'code': 'SKILL_MASTER_INVALID', 'path': '/', 'message': str(exc)})
    findings = tools_core.call('quest.references', {
        'document': document,
        'enemy_ids': sorted({row['id'] for row in enemy_source['entries']}) if enemy_source['found'] else None,
        'item_ids': sorted(int(key) for key in master['items']) if master['found'] else None,
        'skill_ids': sorted(skill_ids) if skill_ids is not None else None,
    })
    for finding in findings:
        if finding['severity'] == 'reference_error':
            finding['message'] = f'Quest {quest_id}: ' + finding['message']
    return diagnostics + findings
