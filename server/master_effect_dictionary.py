"""Filesystem adapter for the Rust master-effect dictionary contract."""
from __future__ import annotations

import re
from pathlib import Path

from . import tools_core
from .storage import atomic_write, read_bytes, safe_relative

FILE = 'out/config/master_effect_dictionary.json'
KINDS = ('skill', 'ability', 'tactics')
HASH = re.compile(r'[0-9a-f]{64}\Z')
MAX_RULES = 500
MAX_FILE = 1024 * 1024


def _kind(value: object) -> str:
    if value not in KINDS:
        raise ValueError('辞書のマスター種別が不正です。')
    return value


def _content(root: Path) -> str | None:
    if not safe_relative(root, FILE).is_file():
        return None
    try:
        return read_bytes(root, FILE, MAX_FILE).decode('utf-8')
    except UnicodeDecodeError as exc:
        raise ValueError('効果辞書JSONの内容が不正です。') from exc


def validated_rules(kind: object, rules: object) -> list[dict]:
    return tools_core.call('effects.validate', {'kind': _kind(kind), 'rules': rules})


def inspect(root: Path, kind: object) -> dict:
    kind = _kind(kind)
    doc = tools_core.call('effects.load', {'content': _content(root)})
    return {'kind': kind, 'rules': doc['rules'][kind], 'sha256': doc['sha256'],
            'path': FILE, 'max_rules': MAX_RULES}


def save(root: Path, kind: object, rules: object, expected_sha256: object) -> dict:
    kind = _kind(kind)
    if expected_sha256 is not None and (type(expected_sha256) is not str or not HASH.fullmatch(expected_sha256)):
        raise ValueError('辞書の更新チェック値が不正です。')
    plan = tools_core.call('effects.change', {
        'content': _content(root), 'kind': kind, 'rules': rules,
        'expected_sha256': expected_sha256,
    })
    outcome = atomic_write(root, FILE, plan['content'].encode('utf-8'),
                           expected_hash=expected_sha256, overwrite=expected_sha256 is not None)
    return {**outcome, 'kind': kind, 'rules': plan['rules']}


def extensions(root: Path | None, kind: str) -> dict:
    """Additional editor CSV values from the validated Rust dictionary."""
    if root is None:
        return {'rules': [], 'sha256': None, 'codes': {}}
    meta = inspect(root, kind)
    extended = tools_core.call('effects.extensions', {'kind': kind, 'rules': meta['rules']})
    return {'rules': meta['rules'], 'sha256': meta['sha256'], **extended}
