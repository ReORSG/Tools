"""Non-destructive conversion of legacy Scene v1 documents to Scene v2.

The original scene_ui_editor.pyw accepts both versions using the same state-
nested assets representation.  No coordinate or resource remapping is needed;
this conversion only adds optional v2 containers and explicit layer order.
"""
from __future__ import annotations

from pathlib import Path

from . import scene_logic
from .paths import checked_path
from .scene_documents import scene_path
from .storage import MAX_READ, read_bytes


def read_preview_scene(root: Path, name: object) -> dict:
    path = scene_path(name)
    checked_path(root, 'scene', path, must_exist=True)
    source = read_bytes(root, path, MAX_READ).removeprefix(b'\xef\xbb\xbf')
    preview = scene_logic.call('preview-scene-document', source)
    if preview['data'].get('scene') != name:
        raise ValueError('シーン名とファイル名が一致しません。')
    return preview


def upgrade_scene(document: dict, *, original_json: bytes | None = None) -> tuple[dict, bool]:
    if not isinstance(document, dict):
        raise ValueError('Sceneはオブジェクトで指定してください。')
    if type(document.get('version')) is not int or document['version'] not in (1, 2):
        raise ValueError('Scene version 1または2を指定してください。')
    if document['version'] == 2:
        return document, False

    source = document if original_json is None else original_json.removeprefix(b'\xef\xbb\xbf')
    return scene_logic.call('upgrade-scene', source), True
