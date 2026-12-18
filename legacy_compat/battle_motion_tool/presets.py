"""Shared, character-independent animation presets and sparse character overrides.

Authoritative content lives in ``base_presets`` and ``character_overrides``. The
legacy ``sequences`` / ``markers`` collections are *transient preview projections*.
No animation duration is stored in a preset: each loaded armature supplies it.
"""
from __future__ import annotations

from copy import deepcopy
import re
from typing import Any

from .core import ACTIONS, CUSTOM_ACTION, EVENT_TYPES, MAX_SEQUENCE_STAGES, MOTIONS, uid, valid_movement

PRESET_KEYS = ('normal_attack', 'special_attack')
EDITABLE_FIELDS = ('action', 'start_tick', 'stages', 'stage_ids', 'wait_after_ticks', 'movement_after', 'loop_ends', 'approved')
MAX_CHARACTER_ID_LENGTH = 96
CHARACTER_ID_PATTERN = re.compile(r'^[a-zA-Z0-9][a-zA-Z0-9_\-.:]{0,95}$')


def validate_character_id(character_id: str) -> str:
    if not isinstance(character_id, str) or not CHARACTER_ID_PATTERN.fullmatch(character_id):
        raise ValueError('Character IDは英数字で始まる96文字以内の英数字・_-. :（空白なし）で指定してください。')
    return character_id


def _new_base(key: str) -> dict:
    motions = list(ACTIONS[key])
    return {'id': f'preset_{key}', 'action': key, 'start_tick': 0,
            'stages': motions, 'stage_ids': [uid('stage') for _ in motions],
            'wait_after_ticks': [0] * len(motions), 'movement_after': [None] * len(motions), 'loop_ends': {},
            'approved': False, 'markers': []}


def ensure_library(project: dict) -> None:
    """Initialize missing fields. Does not silently replace legacy authored data."""
    if 'base_presets' not in project:
        project['base_presets'] = {key: _new_base(key) for key in PRESET_KEYS}
    for base in project['base_presets'].values():
        base.setdefault('movement_after', [None] * len(base.get('stages', [])))
    project.setdefault('character_overrides', {})
    editor = project.setdefault('editor', {})
    editor.setdefault('preset_key', 'normal_attack')
    editor.setdefault('edit_scope', 'base')
    editor.setdefault('character_id', '')
    editor.setdefault('preview_actor_id', '')


def add_preset(project: dict, key: str, *, clone_from: str = 'normal_attack') -> dict:
    """Create a named general-purpose preset (no actor required)."""
    ensure_library(project)
    if not isinstance(key, str) or not CHARACTER_ID_PATTERN.fullmatch(key):
        raise ValueError('Preset名は英数字と_-. :（空白なし）で入力してください。')
    if key in project['base_presets']:
        raise ValueError('同じPreset名はすでに登録されています。')
    if clone_from not in project['base_presets']:
        raise ValueError('複製元Presetが見つかりません。')
    preset = deepcopy(project['base_presets'][clone_from])
    preset['id'] = f'preset_{key}_{uid("copy")}'
    preset['action'] = CUSTOM_ACTION
    # Keep stable stage and marker relationships within the clone.
    mapping = {old: uid('stage') for old in preset['stage_ids']}
    preset['stage_ids'] = [mapping[old] for old in preset['stage_ids']]
    for marker in preset['markers']:
        marker['id'] = uid('marker')
        when = marker['when']
        when['sequence_id'] = preset['id']
        when['stage_id'] = mapping.get(when['stage_id'], when['stage_id'])
    preset['approved'] = False
    project['base_presets'][key] = preset
    return preset


def _dict_diff(original: dict, changed: dict) -> dict:
    """JSON Merge Patch of *only changed fields*; None removes a field.

    Do not copy the whole event: an overridden offset must still inherit later
    changes to e.g. the Voice identifier or its explanatory label.
    """
    diff = {}
    for key in original.keys() | changed.keys():
        if key not in changed:
            diff[key] = None
        elif key not in original:
            diff[key] = deepcopy(changed[key])
        elif isinstance(original[key], dict) and isinstance(changed[key], dict):
            child = _dict_diff(original[key], changed[key])
            if child:
                diff[key] = child
        elif original[key] != changed[key]:
            diff[key] = deepcopy(changed[key])
    return diff


def _merge_patch(source: dict, patch: dict) -> dict:
    result = deepcopy(source)
    for key, change in patch.items():
        if change is None:
            result.pop(key, None)
        elif isinstance(change, dict) and isinstance(result.get(key), dict):
            result[key] = _merge_patch(result[key], change)
        else:
            result[key] = deepcopy(change)
    return result


def _patch_marker(base_marker: dict, patch: dict) -> dict:
    item = _merge_patch(base_marker, patch)
    item['id'] = base_marker['id']
    return item


def effective_preset(project: dict, key: str, character_id: str | None = None) -> tuple[dict, list[dict]]:
    """Return copy of effective sequence and markers without mutating project."""
    ensure_library(project)
    if key not in project['base_presets']:
        raise ValueError('共通Presetが見つかりません。')
    base = project['base_presets'][key]
    seq = {k: deepcopy(base[k]) if k in base else [None] * len(base['stages']) for k in ('id', *EDITABLE_FIELDS)}
    events = deepcopy(base['markers'])
    if character_id:
        validate_character_id(character_id)
        override = project['character_overrides'].get(character_id, {}).get(key, {})
        if 'motion_override' in override:
            for name in EDITABLE_FIELDS:
                if name in override['motion_override']:
                    seq[name] = deepcopy(override['motion_override'][name])
        patches = override.get('event_overrides', {})
        events = [_patch_marker(event, patches[event['id']]) if event['id'] in patches and patches[event['id']] is not None
                  else deepcopy(event) for event in events if event['id'] not in patches or patches[event['id']] is not None]
        events.extend(deepcopy(override.get('added_events', [])))
    # Stage indices track identity even after an individual character reorders.
    indices = {sid: i for i, sid in enumerate(seq['stage_ids'])}
    for event in events:
        when = event.get('when', {})
        if when.get('stage_id') in indices:
            when['stage_index'] = indices[when['stage_id']]
    return seq, events


def _role_actor(project: dict, role: str, preview_actor_id: str | None) -> str | None:
    matches = [a for a in project.get('actors', []) if a.get('role') == role]
    if matches:
        return matches[0]['id']
    return preview_actor_id if role == 'attacker' else None


def activate_preview(project: dict, key: str, character_id: str | None = None,
                     preview_actor_id: str | None = None) -> None:
    """Use the same timeline/pose engine with a selected *sample* actor.

    No per-actor sequence is authored. Only the derived projection has actor_id.
    """
    seq, events = effective_preset(project, key, character_id)
    editor = project['editor']
    editor['preset_key'] = key
    editor['edit_scope'] = 'override' if character_id else 'base'
    editor['character_id'] = character_id or ''
    if preview_actor_id is None:
        preferred = editor.get('preview_actor_id')
        preview_actor_id = preferred if preferred and any(a['id'] == preferred for a in project.get('actors', [])) else None
    if preview_actor_id is None:
        preview_actor_id = next((a['id'] for a in project.get('actors', []) if a.get('role') == 'attacker'), None)
        if preview_actor_id is None and project.get('actors'):
            preview_actor_id = project['actors'][0]['id']
    editor['preview_actor_id'] = preview_actor_id or ''
    seq['actor_id'] = preview_actor_id or ''
    project['sequences'] = [seq]
    project['markers'] = []
    for event in events:
        item = deepcopy(event)
        role = item.get('target_role', 'attacker')
        item['actor_id'] = preview_actor_id if role == 'attacker' else _role_actor(project, role, preview_actor_id)
        project['markers'].append(item)


def _event_for_store(project: dict, marker: dict, preview_actor_id: str | None) -> dict:
    item = deepcopy(marker)
    actor_id = item.pop('actor_id', None)
    target = next((a for a in project.get('actors', []) if a['id'] == actor_id), None)
    if actor_id == preview_actor_id:
        item['target_role'] = item.get('target_role', 'attacker')
    elif target:
        item['target_role'] = target.get('role', 'defender')
    else:
        item['target_role'] = item.get('target_role', 'attacker')
    return item


def commit_preview(project: dict) -> None:
    """Save current GUI edits into base or sparse override; no rendered asset data."""
    ensure_library(project)
    seqs = project.get('sequences', [])
    if not seqs:
        return
    seq = seqs[0]
    editor = project['editor']
    key = editor['preset_key']
    base = project['base_presets'].get(key)
    if base is None:
        raise ValueError('編集中のBase Presetが見つかりません。')
    if seq['id'] != base['id']:
        raise ValueError('プレビューSequenceの識別子が一致しません。')
    updated = {name: deepcopy(seq[name]) if name in seq else [None] * len(seq['stages']) for name in EDITABLE_FIELDS}
    events = [_event_for_store(project, marker, seq.get('actor_id')) for marker in project.get('markers', [])]
    if editor.get('edit_scope') == 'base':
        base.update(updated)
        base['markers'] = events
        return
    character_id = validate_character_id(editor.get('character_id', ''))
    patches: dict[str, dict | None] = {}
    original = {e['id']: e for e in base['markers']}
    edited = {e['id']: e for e in events}
    for mid, original_event in original.items():
        if mid not in edited:
            patches[mid] = None
        elif edited[mid] != original_event:
            patches[mid] = _dict_diff(original_event, edited[mid])
    added = [deepcopy(e) for e in events if e['id'] not in original]
    sequence_diff = {k: deepcopy(v) for k, v in updated.items() if v != base[k]}
    per_character = project['character_overrides'].setdefault(character_id, {})
    if sequence_diff or patches or added:
        result = {}
        if sequence_diff:
            result['motion_override'] = sequence_diff
        if patches:
            result['event_overrides'] = patches
        if added:
            result['added_events'] = added
        per_character[key] = result
    else:
        per_character.pop(key, None)
    if not per_character:
        project['character_overrides'].pop(character_id, None)


def project_for_storage(project: dict) -> dict:
    """Drop derived preview before writing editable project to disk."""
    out = deepcopy(project)
    out['sequences'] = []
    out['markers'] = []
    return out


def validate_library(project: dict, for_export: bool = False) -> list[str]:
    """Validate inherited links and override patch consistency independent of assets."""
    ensure_library(project)
    issues: list[str] = []
    overrides = project['character_overrides']
    if not isinstance(overrides, dict):
        return ['個別Overrideは辞書形式で指定してください。']
    for character_id, by_preset in overrides.items():
        try:
            validate_character_id(character_id)
        except ValueError as exc:
            issues.append(str(exc))
            continue
        if not isinstance(by_preset, dict):
            issues.append(f'{character_id}: Overrideの構造が不正です。')
            continue
        for key, override in by_preset.items():
            if key not in project['base_presets'] or not isinstance(override, dict):
                issues.append(f'{character_id}/{key}: 対応するBase Presetがありません。')
                continue
            base = project['base_presets'][key]
            base_ids = {e['id'] for e in base['markers']}
            for mid in override.get('event_overrides', {}):
                if mid not in base_ids:
                    issues.append(f'{character_id}/{key}: 継承先が削除されたイベント {mid} の個別設定が残っています。')
            seq, events = effective_preset(project, key, character_id)
            issues.extend(_validate_effective(seq, events, f'{character_id}/{key}'))
            if for_export and ('motion_override' in override or 'event_overrides' in override or 'added_events' in override):
                if not seq.get('approved', False):
                    issues.append(f'{character_id}/{key}: 個別Motion設定が未承認です。')
                for marker in events:
                    if marker.get('type') != 'annotation' and (not marker.get('approved') or marker.get('evidence_status') not in ('observed', 'adopted')):
                        issues.append(f'{character_id}/{key}: イベント {marker.get("id")} が未承認です。')
    for key, base in project['base_presets'].items():
        issues.extend(_validate_effective(base, base.get('markers', []), key))
        if for_export:
            if not base.get('approved', False):
                issues.append(f'{key}: 共通Sequenceが未承認です。')
            for marker in base.get('markers', []):
                if marker.get('type') != 'annotation' and (not marker.get('approved') or marker.get('evidence_status') not in ('observed', 'adopted')):
                    issues.append(f'{key}: イベント {marker.get("id")} が未承認です。')
    return issues


def _validate_effective(seq: dict, events: list[dict], context: str) -> list[str]:
    issues: list[str] = []
    stages = seq.get('stages', [])
    ids = seq.get('stage_ids', [])
    waits = seq.get('wait_after_ticks', [])
    if (not isinstance(stages, list) or not 1 <= len(stages) <= MAX_SEQUENCE_STAGES or
            not all(m in MOTIONS for m in stages)):
        issues.append(f'{context}: Motionは有効な名前で1〜{MAX_SEQUENCE_STAGES}件指定してください。')
    if not isinstance(ids, list) or len(ids) != len(stages) or len(set(ids)) != len(ids) or not all(isinstance(sid, str) and sid for sid in ids):
        issues.append(f'{context}: Motion IDが重複または欠落しています。')
    if not isinstance(waits, list) or len(waits) != len(stages) or any(type(v) is not int or v < 0 for v in waits) or (waits and waits[-1] != 0):
        issues.append(f'{context}: Motion間待機時間が不正です。')
    movements = seq.get('movement_after', [None] * len(stages))
    if (not isinstance(movements, list) or len(movements) != len(stages) or
            any(not valid_movement(move) for move in movements) or (movements and movements[-1] is not None)):
        issues.append(f'{context}: Motion間移動は最後以外に設定し、移動先X/Yと正の速度px/frameを入力してください。')
    if seq.get('action') in ACTIONS and stages != list(ACTIONS[seq['action']]):
        issues.append(f'{context}: 固定された攻撃Motionの順序が不正です。自由編集の明示指定が必要です。')
    if seq.get('action') not in ACTIONS and seq.get('action') != CUSTOM_ACTION:
        issues.append(f'{context}: Sequenceの種類が不正です。')
    seen = set()
    for marker in events:
        mid = marker.get('id')
        if mid in seen:
            issues.append(f'{context}: イベントIDが重複しています。')
        seen.add(mid)
        when = marker.get('when', {})
        if marker.get('target_role', 'attacker') not in ('attacker', 'defender'):
            issues.append(f'{context}: {mid} のイベント対象役割が不正です。')
        if marker.get('type') in ('voice_request', 'se_request') and not isinstance(marker.get('settings', {}).get('voice_identifier'), str):
            issues.append(f'{context}: {mid} のVoice/SE識別子が未指定です。')
        if marker.get('type') == 'reaction_motion' and marker.get('settings', {}).get('motion') not in MOTIONS:
            issues.append(f'{context}: {mid} の被弾Motionが不正です。')
        if (marker.get('type') not in EVENT_TYPES or when.get('anchor') not in ('stage_start', 'stage_end') or
                when.get('sequence_id') != seq.get('id') or when.get('stage_id') not in ids or
                type(when.get('offset_ticks')) is not int or
                abs(when.get('offset_ticks')) > 2_592_000):
            issues.append(f'{context}: {mid} の参照Motion/Offsetを再設定してください。')
    return issues


def _remove_editor_only_data(marker: dict) -> None:
    marker.get('settings', {}).pop('preview_number', None)
    marker.pop('note', None)
    if marker.get('type') == 'annotation':
        marker['runtime'] = False


def export_library(project: dict) -> dict:
    """Client binding data; never includes preview actors or absolute local paths."""
    problems = validate_library(project, for_export=True)
    if problems:
        raise ValueError('共通/個別Presetの参照検証に失敗しました:\n' + '\n'.join(problems))
    result = {'schema_version': 1, 'kind': 'battle_motion_timing_preset_export',
              'timebase': {'ticks_per_second': 60},
              'base_presets': deepcopy(project['base_presets']),
              'character_overrides': deepcopy(project['character_overrides']),
              'source_evidence': deepcopy(project.get('source_evidence', {}))}
    layout = project.get('stage_layout', {})
    if isinstance(layout, dict) and layout.get('status') in ('observed', 'adopted'):
        result['stage_layout'] = deepcopy(layout)
    # Strip editorial preview data, retain relative anchors/offsets and symbolic
    # target roles. Referenced character source files stay local to the project.
    for preset in result['base_presets'].values():
        preset['markers'] = [m for m in preset['markers'] if m['type'] != 'annotation']
        for marker in preset['markers']:
            _remove_editor_only_data(marker)
    for by_preset in result['character_overrides'].values():
        for override in by_preset.values():
            override['added_events'] = [m for m in override.get('added_events', []) if m['type'] != 'annotation']
            for patch in override.get('event_overrides', {}).values():
                if patch is not None:
                    patch.pop('note', None)
                    if isinstance(patch.get('settings'), dict):
                        patch['settings'].pop('preview_number', None)
            for marker in override.get('added_events', []):
                _remove_editor_only_data(marker)
    return result


def migrate_legacy_project(project: dict) -> list[str]:
    """Explicitly convert a v0.5 actor-owned project without discarding its work.

    The *first* sequence for each action becomes the common preset. Other
    actor-owned sequences are kept as individual overrides using **temporary**
    legacy IDs. The user must assign real Character IDs before deploying them.
    """
    if 'base_presets' in project:
        return []
    from .core import prepare_relative_timing
    notes = prepare_relative_timing(project)
    old_sequences = deepcopy(project.get('sequences', []))
    old_markers = deepcopy(project.get('markers', []))
    ensure_library(project)
    used_actions: set[str] = set()
    for seq in old_sequences:
        source_action = seq.get('action', CUSTOM_ACTION)
        key = source_action if source_action in PRESET_KEYS else 'legacy_custom'
        if key not in project['base_presets']:
            add_preset(project, key)
        base = project['base_presets'][key]
        markers = []
        for marker in old_markers:
            when = marker.get('when', {})
            if when.get('sequence_id') != seq.get('id'):
                continue
            item = deepcopy(marker)
            item['when']['sequence_id'] = base['id']
            actor = next((a for a in project.get('actors', []) if a['id'] == item.get('actor_id')), None)
            item.pop('actor_id', None)
            item['target_role'] = actor.get('role', 'attacker') if actor else 'attacker'
            item['approved'] = False
            item['evidence_status'] = 'unverified'
            markers.append(item)
        authored = {name: deepcopy(seq.get(name, base[name])) for name in EDITABLE_FIELDS}
        authored['approved'] = False
        if key not in used_actions:
            base.update(authored)
            base['markers'] = markers
            used_actions.add(key)
            notes.append(f'{key}: 旧Actor別Sequenceの先頭を共通Presetとして移しました（再承認が必要）。')
        else:
            legacy_id = 'legacy_' + str(seq.get('actor_id', uid('unknown')))
            validate_character_id(legacy_id)
            # The source stage IDs may differ from the base. The actual motion
            # override therefore remains complete; this is an intentional
            # exceptional conversion, not a generated preset for every actor.
            event_patches = {m['id']: None for m in base.get('markers', [])}
            project['character_overrides'].setdefault(legacy_id, {})[key] = {
                'motion_override': authored,
                'event_overrides': event_patches,
                'added_events': markers,
            }
            notes.append(f'{legacy_id}: 個別差分として保護しました。使用前に本来のCharacter IDへ再指定してください。')
    project['sequences'] = []
    project['markers'] = []
    project['editor']['preset_key'] = next(iter(used_actions), 'normal_attack')
    project['editor']['edit_scope'] = 'base'
    project['editor']['character_id'] = ''
    return notes
