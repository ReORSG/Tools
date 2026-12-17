"""Separate crash-recovery drafts. Never replace an authored source file."""
from __future__ import annotations

import json
from pathlib import Path

from .storage import read_bytes, safe_relative
from engines.motion import core as motion_core
from . import tools_core

MAX_DRAFT_BYTES = 12 * 1024 * 1024


def draft_name(tool: str, relative: str) -> str:
    return tools_core.call('draft.name', {'tool': tool, 'path': relative})


def save_draft(root: Path, tool: str, relative: str, data: dict,
               source_hash: str | None = None) -> str:
    import datetime
    plan = tools_core.call('draft.create', {
        'tool': tool, 'path': relative, 'data': data, 'source_sha256': source_hash,
        'saved_at': datetime.datetime.now(datetime.timezone.utc).isoformat(),
    })
    name = plan['name']
    motion_core.atomic_json_save(json.loads(plan['content']), safe_relative(root, name))
    return name


def load_draft(root: Path, tool: str, relative: str) -> dict | None:
    name=draft_name(tool,relative)
    path=safe_relative(root,name)
    if not path.is_file(): return None
    return tools_core.call('draft.load', {'tool': tool, 'path': relative,
                                         'content': read_bytes(root, name, MAX_DRAFT_BYTES).decode('utf-8')})


def delete_draft(root: Path, tool: str, relative: str) -> None:
    safe_relative(root,draft_name(tool,relative)).unlink(missing_ok=True)
