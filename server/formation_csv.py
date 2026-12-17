"""Adapter for Formation Studio's fixed 13-column Rust CSV contract."""
from __future__ import annotations

from . import tools_core

HEADERS = ['ID', 'Name', 'Description'] + [name for n in range(1, 6) for name in (f'GridID{n}', 'Effect')]


def normalize_studio_csv(text: str) -> bytes:
    return normalize_formation_csv(text)


def normalize_formation_csv(text: str, *, protect_formulas: bool = True,
                            require_sequential_ids: bool = True) -> bytes:
    """Studio adds formula protection; public export retains source display strings."""
    result = tools_core.call('formation.normalize', {
        'csv': text, 'protect_formulas': protect_formulas,
        'require_sequential_ids': require_sequential_ids,
    })
    return result['csv'].encode('utf-8')
