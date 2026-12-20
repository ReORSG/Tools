"""Validate PNG output and create a unique destination without overwriting."""
from __future__ import annotations

import os
import re
from pathlib import Path

from ..storage import safe_relative

EXPORT_FOLDER = 'out/viewer'
MAX_EXPORT_BYTES = 24 * 1024 * 1024


def _safe_file_label(text: str) -> str:
    if not isinstance(text, str) or not text:
        return 'export'
    label = re.sub(r'[^\w.-]+', '_', text, flags=re.UNICODE).strip('._')[:90]
    return label or 'export'


def save_png(root: Path, png: bytes, label: str) -> dict:
    if not isinstance(png, bytes) or len(png) > MAX_EXPORT_BYTES:
        raise ValueError('画像の容量が上限を超えています。')
    from ..raster_bridge import decode
    if not png.startswith(b'\x89PNG\r\n\x1a\n'):
        raise ValueError('PNG image format is invalid')
    size = decode(png, metadata_only=True)
    name = _safe_file_label(label)
    folder = safe_relative(root, EXPORT_FOLDER + '/marker').parent
    folder.mkdir(parents=True, exist_ok=True)
    for suffix in range(1, 10000):
        relative = f'{EXPORT_FOLDER}/{name}{"" if suffix == 1 else "_" + str(suffix)}.png'
        target = safe_relative(root, relative)
        try:
            with target.open('xb') as handle:
                handle.write(png)
                handle.flush()
                os.fsync(handle.fileno())
            return {'path': relative, 'bytes': len(png), 'width': size[0], 'height': size[1]}
        except FileExistsError:
            continue
    raise ValueError('画像ファイル名の空き番号がありません。')
