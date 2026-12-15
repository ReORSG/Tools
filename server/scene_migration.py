"""Non-destructive conversion of legacy Scene v1 documents to Scene v2.

The original scene_ui_editor.pyw accepts both versions using the same state-
nested assets representation.  No coordinate or resource remapping is needed;
this conversion only adds optional v2 containers and explicit layer order.
"""
from __future__ import annotations

import json
import subprocess
from pathlib import Path

from engines.json_encoding import compact_json_bytes

MANIFEST = Path(__file__).resolve().parent.parent / 'Cargo.toml'


def upgrade_scene(document: dict) -> tuple[dict, bool]:
    if not isinstance(document, dict):
        raise ValueError('Sceneはオブジェクトで指定してください。')
    if type(document.get('version')) is not int or document['version'] not in (1, 2):
        raise ValueError('Scene version 1または2を指定してください。')
    if document['version'] == 2:
        return document, False

    try:
        process = subprocess.run(
            ('cargo', 'run', '--quiet', '--offline', '--locked', '--manifest-path', str(MANIFEST)),
            input=compact_json_bytes(document), capture_output=True, check=False,
            cwd=MANIFEST.parent,
        )
    except OSError as error:
        raise ValueError(f'SceneLogic migration could not start: {error}') from error
    if process.returncode:
        raise ValueError(process.stderr.decode('utf-8', errors='replace').strip())
    return json.loads(process.stdout), True
