"""Host adapter for the Rust motion preset library."""
from __future__ import annotations

import uuid

from . import tools_core


def _ids(count: int) -> list[str]:
    return [uuid.uuid4().hex for _ in range(count)]


def new_motion_project() -> dict:
    return tools_core.call('motion.new_project', {'new_ids': _ids(6)})


def edit_project(project: dict, action: str, parameters: dict, count: int = 0) -> dict:
    return tools_core.call('motion.edit', {'project': project, 'action': action,
                                           'parameters': parameters, 'new_ids': _ids(count)})


def validate_library(project: dict) -> list[str]:
    return tools_core.call('motion.validate_library', {'project': project})


def motion_summary(project: dict, key: str = 'normal_attack', character_id: str = '') -> dict:
    return tools_core.call('motion.summary', {'project': project, 'key': key, 'character_id': character_id})


def update_motion(project: dict, key: str, character_id: str, seq: dict, markers: list[dict]) -> dict:
    updated = edit_project(project, 'update_library', {'key': key, 'character_id': character_id,
                                                       'sequence': seq, 'markers': markers})
    summary = motion_summary(updated, key, character_id)
    project.clear()
    project.update(updated)
    return summary


def add_preset(project: dict, key: str, clone_from: str) -> dict:
    base = project.get('base_presets', {}).get(clone_from, {})
    count = 1 + len(base.get('stage_ids', [])) + len(base.get('markers', []))
    return edit_project(project, 'add_preset', {'key': key, 'clone_from': clone_from}, count)


def export_library(project: dict) -> dict:
    return tools_core.call('motion.export_library', {'project': project})
