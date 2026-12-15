"""Decode Scene and motion plist sources."""
import plistlib
from typing import BinaryIO

MAX_PLIST_BYTES = 20 * 1024 * 1024
BINARY_HEADER = b'bplist00'


def load(source: BinaryIO):
    if source.read(len(BINARY_HEADER)) != BINARY_HEADER:
        source.seek(0)
        return plistlib.load(source)

    source.seek(0)
    raw = source.read(MAX_PLIST_BYTES + 1)
    if len(raw) > MAX_PLIST_BYTES:
        raise ValueError('バイナリ plist のファイルサイズが上限を超えています。')
    from server.scene_logic import call
    return _decode(call('decode-binary-plist', raw))


def _decode(value):
    if isinstance(value, dict):
        if 'data' in value:
            return bytes.fromhex(value['data'])
        return {key: _decode(item) for key, item in value['object'].items()}
    if isinstance(value, list):
        return [_decode(item) for item in value]
    return value
