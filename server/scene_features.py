"""Scene v2 interaction validation and preview action evaluation.

UI-independent counterpart of the original Scene Editor's scroll/transition/
event validation. Never execute game or scene transitions from authoring data.
"""
from __future__ import annotations

from typing import Any

from . import scene_logic
from .scene_documents import WINDOWS_RESERVED

from .scene_validation.contract import (
    MAX_EVENTS as MAX_EVENTS, MAX_SCROLL_GROUPS, MAX_SHOW_DEPTH, SCENE_NAME as SCENE_NAME,
    SCROLL_CENTER_LIMIT as SCROLL_CENTER_LIMIT, SCROLL_EVENTS as SCROLL_EVENTS,
    SHOW_EXISTING_EVENT as SHOW_EXISTING_EVENT, VALID_WIDGETS, WIDGET_RECORD_GROUPS,
    issue as _issue,
)
from .scene_validation.events import EventChecks
from .scene_validation.scroll import check_actions, membership_for


def _reference_index(document: dict) -> dict[str, dict]:
    result = {}
    assets = document.get('assets', {})
    ui = assets.get('ui', {}) if isinstance(assets, dict) else {}
    if not isinstance(ui, dict):
        return result
    for group in VALID_WIDGETS:
        for name, record in (ui.get(group, {}) if isinstance(ui.get(group, {}), dict) else {}).items():
            if isinstance(record, dict):
                result[f'ui.{group}.{name}'] = record
    for name, record in (assets.get('animation', {}) if isinstance(assets.get('animation', {}), dict) else {}).items():
        if isinstance(record, dict):
            result[f'animation.{name}'] = record
    return result


def _scroll_reference_index(roots: dict[str, dict], issues: list[dict]) -> dict[str, dict]:
    """Resolve canonical refs of normal and event-added widgets before membership.

    A child's existence is independent of the current ON/OFF state of its
    owning toggle. Match the preview's eight-level show traversal. Keep this
    index separate from root-only contracts such as hide.target, show_existing.target and asset_order.
    """
    refs = dict(roots)
    pending = [(ref, item, 0) for ref, item in roots.items()
               if ref.startswith('ui.toggle button.')]
    while pending:
        owner, item, depth = pending.pop()
        events = item.get('events', [])
        if not isinstance(events, list):
            continue
        for index, event in enumerate(events):
            if not isinstance(event, dict) or event.get('type') != 'show':
                continue
            label = f'{owner}.events[{index}]'
            spec = event.get('asset')
            if not isinstance(spec, dict):
                continue  # The event-format validator reports malformed events.
            group, name, data = spec.get('group'), spec.get('name'), spec.get('data')
            if group not in (*VALID_WIDGETS, 'animation') or not isinstance(name, str) or not name or not isinstance(data, dict):
                _issue(issues, f'{label}: 追加表示アセットの参照形式が不正です。')
                continue
            if depth >= MAX_SHOW_DEPTH:
                _issue(issues, f'{label}: 追加表示のネストは{MAX_SHOW_DEPTH}階層までです。')
                continue
            ref = f'animation.{name}' if group == 'animation' else f'ui.{group}.{name}'
            if ref in refs:
                _issue(issues, f'{label}: アセット参照名が重複しています: {ref}')
            refs.setdefault(ref, data)
            if group == 'toggle button':
                pending.append((ref, data, depth + 1))
    return refs


def validate_transition(value: Any, label: str, issues: list[dict]) -> None:
    _validate_transition_bindings([(label, value)], issues)


def _validate_transition_bindings(bindings: list[tuple[str, Any]], issues: list[dict]) -> None:
    if not bindings:
        return
    try:
        results = scene_logic.call('validate-transition-bindings', [value for _, value in bindings])
    except ValueError as error:
        _issue(issues, f'シーン遷移を検証できませんでした。{error}')
        return
    if len(results) != len(bindings):
        _issue(issues, 'シーン遷移の検証結果の件数が一致しません。')
        return
    for (label, value), issue in zip(bindings, results):
        if issue is not None:
            _issue(issues, f'{label}: シーン遷移の設定が不正です。({issue})')
            continue
        if value['mode'] == 'back':
            continue
        destinations = [value] if value['mode'] == 'normal' else value['routes']
        for destination in destinations:
            if WINDOWS_RESERVED.match(destination['scene']):
                _issue(issues, f"{label}: 遷移先にWindowsの予約名は使用できません。({destination['scene']})")


def iter_scene_widgets(document, *, reverse_siblings=True):
    """Yield authored widgets and show children with their diagnostic paths."""
    if not isinstance(document, dict):
        return
    assets = document.get('assets')
    if not isinstance(assets, dict):
        return
    ui = assets.get('ui')
    if not isinstance(ui, dict):
        return
    widgets = []
    for group in WIDGET_RECORD_GROUPS:
        entries = assets.get('animation', {}) if group == 'animation' else ui.get(group, {})
        if isinstance(entries, dict):
            for name, record in entries.items():
                if isinstance(record, dict):
                    ref = f'animation.{name}' if group == 'animation' else f'ui.{group}.{name}'
                    widgets.append((ref, group, record, 0))
    events = [record.get('events') if group == 'toggle button' else None
              for _, group, record, _ in widgets]
    children = {}
    if any(isinstance(value, list) and value for value in events):
        for owner, index in scene_logic.call('draft-show-links', events):
            ref, _, record, depth = widgets[owner]
            spec = record['events'][index]['asset']
            child = len(widgets)
            widgets.append((f'{ref}.events[{index}].asset.data', spec['group'], spec['data'], depth + 1))
            children.setdefault(owner, []).append(child)
    def stack_order(slots):
        return slots if reverse_siblings else reversed(slots)

    # Keep each caller's diagnostic order while Rust resolves the child links.
    pending = list(stack_order(range(len(events))))
    while pending:
        slot = pending.pop()
        yield widgets[slot]
        pending.extend(stack_order(children.get(slot, ())))


def validate_interactions(document: dict) -> list[dict]:
    issues: list[dict] = []
    if not isinstance(document, dict):
        return [{'severity': 'error', 'message': 'SceneはJSONオブジェクトが必要です。'}]
    refs = _reference_index(document)
    try:
        visual_index = scene_logic.call('scroll-visual-index', document)
    except ValueError:
        visual_index = None
    scroll_refs = (visual_index or {}).get('records')
    if visual_index is not None and 'invalid_layer' in visual_index:
        _issue(issues, f"追加表示の layer={visual_index['invalid_layer']} が重複しているか、描画順の範囲外です。")
    if visual_index is not None and 'invalid_show' in visual_index:
        _issue(issues, f"{visual_index['invalid_show']}: 追加表示のアセット参照、layer、または読み込み設定が不正です。")
    if scroll_refs is None:
        # Keep per-event diagnostics for drafts whose shared layout is incomplete.
        scroll_refs = _scroll_reference_index(refs, issues)
    groups = document.get('scroll_groups', {})
    if not isinstance(groups, dict) or len(groups) > MAX_SCROLL_GROUPS:
        return [{'severity': 'error', 'message': 'スクロールグループは128件以下のオブジェクトにしてください。'}]
    membership = membership_for(groups, scroll_refs, issues)
    assets = document.get('assets', {})
    checks = EventChecks(refs, issues)
    toggle_groups = checks.collect(assets, groups, membership)
    checks.validate_audio(assets)
    _validate_transition_bindings(checks.bindings, issues)
    for group_name, members in toggle_groups.items():
        if len(members) < 2:
            _issue(issues, f'グループ {group_name}: 排他スイッチは2個以上必要です。')
        if sum(record.get('default') == 'on' for _, record in members) != 1:
            _issue(issues, f'グループ {group_name}: 初期ONのスイッチを1個にしてください。')
    check_actions(groups, scroll_refs, membership, issues)
    return issues
