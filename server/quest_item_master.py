"""Quest's single authoritative Offline Item ID namespace."""
from __future__ import annotations
from pathlib import Path
from .master_paths import OFFLINE_ITEM_PATH
from .storage import read_bytes, safe_relative
from .extra_masters import parse_csv, validate_rows, MAX_BYTES

ITEM_MASTER_PATH = OFFLINE_ITEM_PATH


def _validate_csv_location(root: Path, relative: str) -> Path:
    if relative != ITEM_MASTER_PATH:
        raise ValueError(f'QuestのアイテムCSVは{ITEM_MASTER_PATH}を指定してください。旧Item IDは自動変換しません。')
    return safe_relative(root, relative)


def item_master_files(root: Path) -> dict:
    path = _validate_csv_location(root, ITEM_MASTER_PATH)
    return {'files': [{'path': ITEM_MASTER_PATH, 'size': path.stat().st_size}] if path.is_file() else []}


def load_item_master(root: Path, selected_path: str | None = None) -> dict:
    location = selected_path if selected_path is not None else ITEM_MASTER_PATH
    path = _validate_csv_location(root, location)
    if not path.is_file():
        if selected_path is not None:
            raise ValueError(f'Offline Item CSVが見つかりません: {location}')
        return {'found': False, 'path': location, 'items': {}}
    rows = parse_csv('offline_item', read_bytes(root, location, MAX_BYTES))
    validate_rows('offline_item', rows)
    return {'found': True, 'path': location, 'items': {row[0]: row[1] if row[1].strip() else f'Item #{row[0]}' for row in rows}}
