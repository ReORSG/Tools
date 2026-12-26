"""Filesystem adapter for reusable Rust Quest generation conditions."""
from __future__ import annotations

from pathlib import Path

from . import tools_core
from .quest_item_master import ITEM_MASTER_PATH
from .storage import atomic_write, read_bytes, safe_relative

FILE = 'out/.development_tool_suite/quest_random_presets.json'
MAX_FILE = 2 * 1024 * 1024


def _content(root: Path) -> str | None:
    if not safe_relative(root, FILE).exists():
        return None
    return read_bytes(root, FILE, MAX_FILE).decode('utf-8')


def _check_paths(root: Path, presets: list[dict]) -> None:
    # The core validates logical paths; the host still checks actual filesystem traversal.
    for row in presets:
        conditions = row['conditions']
        path = conditions.get('item_master_path')
        if not path and (conditions['drop_rules'] or conditions.get('clear_rewards')):
            path = ITEM_MASTER_PATH
        if path:
            safe_relative(root, path)


def load(root: Path) -> dict:
    result = tools_core.call('quest.presets_load', {'content': _content(root)})
    _check_paths(root, result['presets'])
    return result


def change(root: Path, request: dict) -> dict:
    content = _content(root)
    current = tools_core.call('quest.presets_load', {'content': content})
    _check_paths(root, current['presets'])
    plan = tools_core.call('quest.presets_change', {'content': content, 'request': request})
    _check_paths(root, plan['presets'])
    expected = plan['expected_sha256']
    saved = atomic_write(root, FILE, plan['content'].encode('utf-8'),
                         expected_hash=expected, overwrite=expected is not None)
    return {'presets': plan['presets'], 'sha256': saved['sha256'], 'backup': saved['backup']}
