"""Explicit local-only audio preview support.

An HCA decoder is never downloaded or searched on PATH. The user must enable
HCA preview explicitly in the Scene editor before the packaged decoder runs.
The source audio and the Scene JSON are never modified.
"""
from __future__ import annotations

import base64
from pathlib import Path

from .storage import _native


def audio_preview(root: Path, path: str, source: Path, *, allow_hca: bool = False,
                  known_sha256: str = '') -> dict[str, str]:
    metadata, content = _native('audio', root, path=path, allow_hca=allow_hca,
                                known_sha256=known_sha256)
    result = {'sha256': metadata['sha256']}
    if 'mime' in metadata:
        result['uri'] = 'data:' + metadata['mime'] + ';base64,' + base64.b64encode(content).decode('ascii')
    return result
