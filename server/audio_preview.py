"""Explicit local-only audio preview support.

An HCA decoder is never downloaded or searched on PATH. The user must enable
HCA preview explicitly in the Scene editor before the packaged decoder runs.
The source audio and the Scene JSON are never modified.
"""
from __future__ import annotations

import base64
import subprocess
import tempfile
from pathlib import Path

from .storage import StorageError, safe_relative, sha256
from .asset_dictionary import hash_file

MIME_TYPES = {
    '.wav': 'audio/wav', '.mp3': 'audio/mpeg',
    '.ogg': 'audio/ogg', '.flac': 'audio/flac',
}
DECODE_TIMEOUT_SECONDS = 45
DECODER = Path('vgmstream-win64') / 'vgmstream-cli.exe'


def audio_preview(root: Path, path: str, source: Path, *, allow_hca: bool = False,
                  known_sha256: str = '') -> dict[str, str]:
    suffix = source.suffix.lower()
    if suffix in MIME_TYPES:
        # Audio preview has no fixed file-size cap. Keep path validation
        # separate from the generic bounded document reader.
        content = safe_relative(root, path, must_exist=True).read_bytes()
        media_type = MIME_TYPES[suffix]
        digest = sha256(content)
        if digest == known_sha256:
            return {'sha256': digest}
    elif suffix == '.hca':
        if not allow_hca:
            raise StorageError('HCA音声の試聴は、音声素材の画面で外部デコーダーの使用を許可してください。')
        decoder = root / DECODER
        if decoder.is_symlink() or not decoder.is_file() or (root / 'vgmstream-win64').is_symlink():
            raise StorageError('HCA試聴にはアプリ内のvgmstream-win64/vgmstream-cli.exeが必要です。')
        digest = hash_file(source)
        if digest == known_sha256:
            return {'sha256': digest}
        with tempfile.TemporaryDirectory(prefix='scene_audio_preview_') as directory:
            output = Path(directory) / 'preview.wav'
            command = [str(decoder), '-i', '-o', str(output), str(source)]
            try:
                result = subprocess.run(
                    command,
                    capture_output=True,
                    text=True,
                    errors='replace',
                    timeout=DECODE_TIMEOUT_SECONDS,
                    cwd=str(decoder.parent),
                    check=False,
                    creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0),
                )
            except (OSError, subprocess.TimeoutExpired) as exc:
                raise StorageError('HCAのデコードに失敗しました。デコーダーと音源を確認してください。') from exc
            if result.returncode or not output.is_file():
                raise StorageError('HCAのデコードに失敗しました。音源とデコーダーの対応形式を確認してください。')
            content = output.read_bytes()
            if not content.startswith(b'RIFF') or content[8:12] != b'WAVE':
                raise StorageError('デコード結果がWAV形式ではありません。')
            media_type = 'audio/wav'
        if hash_file(source) != digest:
            raise StorageError('試聴準備中に音源が更新されました。')
    else:
        raise StorageError('この音源形式は試聴できません。')
    return {'sha256': digest, 'uri': 'data:' + media_type + ';base64,' + base64.b64encode(content).decode('ascii')}
