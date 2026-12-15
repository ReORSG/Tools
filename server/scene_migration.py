"""Non-destructive conversion of legacy Scene v1 documents to Scene v2.

The original scene_ui_editor.pyw accepts both versions using the same state-
nested assets representation.  No coordinate or resource remapping is needed;
this conversion only adds optional v2 containers and explicit layer order.
"""
from __future__ import annotations

from . import scene_logic


def upgrade_scene(document: dict) -> tuple[dict, bool]:
    if not isinstance(document, dict):
        raise ValueError('Sceneはオブジェクトで指定してください。')
    if type(document.get('version')) is not int or document['version'] not in (1, 2):
        raise ValueError('Scene version 1または2を指定してください。')
    if document['version'] == 2:
        return document, False

    return scene_logic.call('upgrade-scene', document), True
