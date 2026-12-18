"""Native Quest index, editor-only title catalog and transactional renumbering."""
from __future__ import annotations

import uuid
from datetime import datetime, timezone
from pathlib import Path

from engines.json_encoding import compact_json_bytes
from .storage import _native

QUEST_FOLDER = 'out/quest'
MAX_FILE_SIZE = 5 * 1024 * 1024


def quest_index(root: Path) -> dict:
    return _native('quest_index', root)


def set_quest_title(root: Path, *, quest_id: int, title: str, revision: str) -> dict:
    return _native('quest_title', root, id=quest_id, title=title, revision=revision)


def reorder_quests(root: Path, *, ordered_paths: list[str], revision: str) -> dict:
    identifier = datetime.now(timezone.utc).strftime('%Y%m%d_%H%M%S_') + uuid.uuid4().hex[:10]
    return _native('quest_reorder', root, content=compact_json_bytes({
        'ordered_paths': ordered_paths, 'revision': revision, 'backup_id': identifier,
    }))
