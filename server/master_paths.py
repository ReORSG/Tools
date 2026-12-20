"""Canonical and legacy master CSV locations, relative to the suite root.

``out`` is the writable asset repository. Older masters are readable only;
transferring their contents requires an explicit save to the canonical root.
"""
from __future__ import annotations

from pathlib import PurePosixPath

MASTER_ROOT = 'out/data'
LEGACY_ROOT = 'assets/data'
OFFLINE_ITEM_KIND = 'offline_item'
OFFLINE_ITEM_PATH = f'{MASTER_ROOT}/item/offline_item_master.csv'
MASTER_KINDS = frozenset({'character', 'skill', 'ability', 'tactics', OFFLINE_ITEM_KIND})


def default_master_path(kind: str) -> str:
    if kind not in MASTER_KINDS:
        raise ValueError('不明なMaster種別です。')
    if kind == OFFLINE_ITEM_KIND:
        return OFFLINE_ITEM_PATH
    return f'{MASTER_ROOT}/{kind}/{kind}_master.csv'


def browse_folders(kind: str) -> tuple[str, ...]:
    if kind not in MASTER_KINDS:
        raise ValueError('不明なMaster種別です。')
    if kind == OFFLINE_ITEM_KIND:
        return (f'{MASTER_ROOT}/item',)
    return (f'{MASTER_ROOT}/{kind}', f'{LEGACY_ROOT}/{kind}')


def writable_master_path(kind: str, relative: str) -> bool:
    """Use exact path segments, and require a direct CSV child of its kind folder."""
    if kind not in MASTER_KINDS or not isinstance(relative, str):
        return False
    if kind == OFFLINE_ITEM_KIND:
        return relative == OFFLINE_ITEM_PATH
    parent = PurePosixPath(f'{MASTER_ROOT}/{kind}')
    path = PurePosixPath(relative)
    return path.parent == parent and path.suffix.lower() == '.csv' and bool(path.name)
