"""Non-destructive conversion of legacy Scene v1 documents to Scene v2.

The original scene_ui_editor.pyw accepts both versions using the same state-
nested assets representation.  No coordinate or resource remapping is needed;
this conversion only adds optional v2 containers and explicit layer order.
"""
from __future__ import annotations

import copy

SCENE_GROUPS = ('image', 'button', 'toggle button', 'window')


def upgrade_scene(document: dict) -> tuple[dict, bool]:
    if not isinstance(document, dict):
        raise ValueError('Sceneはオブジェクトで指定してください。')
    if type(document.get('version')) is not int or document['version'] not in (1, 2):
        raise ValueError('Scene version 1または2を指定してください。')
    if document['version'] == 2:
        return document, False

    result = copy.deepcopy(document)
    assets = result.get('assets')
    if not isinstance(assets, dict):
        raise ValueError('Scene v1にassetsがありません。')
    ui = assets.get('ui')
    if not isinstance(ui, dict) or not isinstance(ui.get('image'), dict) or not isinstance(ui.get('button'), dict):
        raise ValueError('Scene v1にassets.ui.image/buttonがありません。')
    for name in SCENE_GROUPS:
        if name not in ui:
            ui[name] = {}
        elif not isinstance(ui[name], dict):
            raise ValueError(f'Scene v1のassets.ui.{name}が不正です。')
    for name in ('background', 'bgm', 'se', 'animation'):
        if name not in assets:
            assets[name] = {}
        elif not isinstance(assets[name], dict):
            raise ValueError(f'Scene v1のassets.{name}が不正です。')
    for name in ('critical', 'prefetch'):
        if name not in result:
            result[name] = []
        elif not isinstance(result[name], list):
            raise ValueError(f'Scene v1の{name}が不正です。')
    if 'asset_order' not in result:
        result['asset_order'] = [f'ui.{name}.{key}'
                                 for name in SCENE_GROUPS for key in ui[name]] + [
                                     f'animation.{key}' for key in assets['animation']]
    result['version'] = 2
    return result, True
