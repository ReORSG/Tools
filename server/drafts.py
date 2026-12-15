"""Separate crash-recovery drafts. Never replace an authored source file."""
from __future__ import annotations

from engines.json_encoding import compact_json_bytes

import hashlib
import json
from pathlib import Path
from typing import Any

from .storage import read_bytes, safe_relative
from .bridge import motion_core

MAX_DRAFT_BYTES = 12 * 1024 * 1024
VALID_TOOLS = frozenset({'motion', 'quest', 'scene'})


def draft_name(tool: str, relative: str) -> str:
    if tool not in VALID_TOOLS:
        raise ValueError('ツール種類が不正です。')
    if not isinstance(relative,str) or len(relative)>512:
        raise ValueError('保存先が不正です。')
    digest=hashlib.sha256(relative.encode('utf-8')).hexdigest()[:20]
    return f'.development_tool_suite/drafts/{tool}_{digest}.draft.json'


def save_draft(root: Path, tool: str, relative: str, data: dict,
               source_hash: str | None = None) -> str:
    import datetime
    name=draft_name(tool,relative)
    safe_relative(root,name)
    document={'draft_version':1,'tool':tool,'source_path':relative,
              'source_sha256':source_hash,
              'saved_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),
              'data':data}
    encoded=compact_json_bytes(document)
    if len(encoded)>MAX_DRAFT_BYTES:
        raise ValueError('下書きの容量が上限を超えています。')
    motion_core.atomic_json_save(document,safe_relative(root,name))
    return name


def load_draft(root: Path, tool: str, relative: str) -> dict | None:
    name=draft_name(tool,relative)
    path=safe_relative(root,name)
    if not path.is_file(): return None
    doc=json.loads(read_bytes(root,name,MAX_DRAFT_BYTES))
    if (not isinstance(doc,dict) or doc.get('draft_version')!=1 or
        doc.get('source_path')!=relative or doc.get('tool')!=tool or
        not isinstance(doc.get('data'),dict)):
        raise ValueError('復旧データの形式が不正です。')
    return doc


def delete_draft(root: Path, tool: str, relative: str) -> None:
    safe_relative(root,draft_name(tool,relative)).unlink(missing_ok=True)
