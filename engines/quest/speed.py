"""Canonical character speed levels derived from character.md.

The character specification states SS9 is level zero and each successively
slower rank increments the level by one.  The nine numbered SS ranks are
followed by eight letter ranks, each ordered +, plain, -.

Do not parse speed levels from arbitrary user data or prose at runtime: this
mapping is part of the Quest schema and must remain stable for saved JSON.
"""
from __future__ import annotations

from types import MappingProxyType

NUMBERED_SS_RANKS = tuple(f'SS{rank}' for rank in range(9, 0, -1))
LETTER_RANKS = ('SS', 'S', 'A', 'B', 'C', 'D', 'E', 'F')
RANK_SUFFIXES = ('+', '', '-')
SPEED_LABELS = NUMBERED_SS_RANKS + tuple(
    f'{rank}{suffix}' for rank in LETTER_RANKS for suffix in RANK_SUFFIXES
)
SPEED_TO_LEVEL = MappingProxyType({label: level for level, label in enumerate(SPEED_LABELS)})
MAX_SPEED_LEVEL = len(SPEED_LABELS) - 1


def is_speed_level(value: object) -> bool:
    """Speed is a closed integer range [0, 32], not an arbitrary float."""
    return type(value) is int and 0 <= value <= MAX_SPEED_LEVEL


def speed_entries() -> list[dict[str, str | int]]:
    """Return a fresh, JSON-serializable list ordered fastest to slowest."""
    return [{'label': label, 'value': level} for level, label in enumerate(SPEED_LABELS)]
