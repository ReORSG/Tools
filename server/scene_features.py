"""Scene v2 interaction validation and preview action evaluation.

UI-independent counterpart of the original Scene Editor's scroll/transition/
event validation. Never execute game or scene transitions from authoring data.
"""
from __future__ import annotations

import math
import re
from typing import Any

from .scene_documents import valid_scene_name

SCENE_NAME = re.compile(r"^[\w.-]{1,128}$", re.UNICODE)
CONDITION_NAME = re.compile(r"^[A-Za-z_]{1,128}$")
SHOW_EXISTING_EVENT = 'show_existing'
SCROLL_EVENTS = frozenset({'show_scroll_group', 'hide_scroll_group', 'toggle_scroll_group'})
VALID_WIDGETS = ('image', 'button', 'toggle button', 'window')
WIDGET_RECORD_GROUPS = ('image', 'button', 'toggle button', 'window', 'animation')
MAX_EVENTS = 500
MAX_SHOW_DEPTH = 8
MAX_SCROLL_GROUPS = 128
MAX_SCENE_ROUTES = 64


def _issue(items: list[dict], message: str) -> None:
    items.append({'severity': 'error', 'message': message})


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
    if value is None:
        return
    if not isinstance(value, dict):
        _issue(issues, f'{label}: 遷移設定はオブジェクトにしてください。')
        return
    if value.get('mode') == 'normal':
        if set(value) != {'mode', 'scene'} or not valid_scene_name(value.get('scene')):
            _issue(issues, f'{label}: 通常遷移のシーン名が不正です。')
    elif value.get('mode') == 'conditional':
        routes = value.get('routes')
        if set(value) != {'mode', 'routes'} or not isinstance(routes, list) or not 1 <= len(routes) <= MAX_SCENE_ROUTES:
            _issue(issues, f'{label}: 条件付き遷移は1〜{MAX_SCENE_ROUTES}件必要です。')
            return
        seen = set()
        for i, route in enumerate(routes):
            if not isinstance(route, dict) or set(route) != {'scene', 'condition'}:
                _issue(issues, f'{label}.routes[{i}]: sceneとconditionが必要です。')
                continue
            name, scene = route.get('condition'), route.get('scene')
            if not isinstance(name, str) or not CONDITION_NAME.fullmatch(name) or name in seen:
                _issue(issues, f'{label}.routes[{i}]: 条件名が無効または重複しています。')
            else:
                seen.add(name)
            if not valid_scene_name(scene):
                _issue(issues, f'{label}.routes[{i}]: シーン名が不正です。')
    else:
        _issue(issues, f'{label}: 遷移モードはnormal/conditionalのいずれかにしてください。')


def iter_scene_widgets(document):
    """Yield authored widgets and show children with their diagnostic paths."""
    if not isinstance(document, dict):
        return
    assets = document.get('assets')
    if not isinstance(assets, dict):
        return
    ui = assets.get('ui')
    if not isinstance(ui, dict):
        return
    pending = []
    for group in WIDGET_RECORD_GROUPS:
        entries = assets.get('animation', {}) if group == 'animation' else ui.get(group, {})
        if isinstance(entries, dict):
            for name, record in entries.items():
                if isinstance(record, dict):
                    ref = f'animation.{name}' if group == 'animation' else f'ui.{group}.{name}'
                    pending.append((ref, group, record, 0))
    while pending:
        ref, group, record, depth = pending.pop()
        yield ref, group, record, depth
        if group != 'toggle button' or depth >= MAX_SHOW_DEPTH:
            continue
        events = record.get('events')
        if not isinstance(events, list):
            continue
        for index, event in enumerate(events):
            if not isinstance(event, dict) or event.get('type') != 'show':
                continue
            spec = event.get('asset')
            if isinstance(spec, dict) and spec.get('group') in WIDGET_RECORD_GROUPS and isinstance(spec.get('data'), dict):
                pending.append((f'{ref}.events[{index}].asset.data', spec['group'], spec['data'], depth+1))


def validate_interactions(document: dict) -> list[dict]:
    issues: list[dict] = []
    if not isinstance(document, dict):
        return [{'severity': 'error', 'message': 'SceneはJSONオブジェクトが必要です。'}]
    refs = _reference_index(document)
    from . import scene_logic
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
    membership = {}
    sizes = []
    member_lists = []
    for name, record in groups.items():
        if not isinstance(name, str) or not SCENE_NAME.fullmatch(name) or not isinstance(record, dict):
            _issue(issues, f'スクロールグループ {name}: 名前または設定が不正です。')
            continue
        required = {'px','py','width','height','scroll_x','scroll_y','members'}
        if set(record) != required:
            _issue(issues, f'{name}: グループ設定のキーが不足または過剰です。')
            continue
        for key in ('px','py','width','height'):
            v = record[key]
            if type(v) not in (int,float) or not math.isfinite(v) or abs(v)>100000:
                _issue(issues, f'{name}: {key}は有限数が必要です。')
        dimensions = [record['width'], record['height']]
        if all(type(value) in (int, float) and math.isfinite(value) and abs(value) <= 100000
               for value in dimensions):
            sizes.append((name, dimensions))
        if type(record['scroll_x']) is not bool or type(record['scroll_y']) is not bool:
            _issue(issues, f'{name}: scroll_x/scroll_yは真偽値が必要です。')
        members = record['members']
        if not isinstance(members, list) or any(not isinstance(ref,str) for ref in members):
            _issue(issues, f'{name}: membersはアセット参照の配列が必要です。')
            continue
        member_lists.append((name, members))
    if sizes or member_lists:
        checked = scene_logic.call('scroll-config-checks', [sizes, list(scroll_refs), member_lists])
        for name in checked['invalid_sizes']:
            _issue(issues, f'{name}: 幅は1〜7680、高さは1〜4320で指定してください。')
        if checked['membership'] is not None:
            membership = checked['membership']
        else:
            # Retain each offending reference in draft diagnostics.
            for name, members in member_lists:
                if len(members) != len(set(members)):
                    _issue(issues, f'{name}: membersが重複しています。')
                for ref in members:
                    if ref not in scroll_refs:
                        _issue(issues, f'{name}: 対象アセットがありません: {ref}')
                    if ref in membership:
                        _issue(issues, f'{name}: 1要素を複数のグループに入れることはできません: {ref}')
                    membership.setdefault(ref, name)
    assets = document.get('assets', {})
    sounds = assets.get('se', {}) if isinstance(assets, dict) else {}
    if not isinstance(sounds, dict):
        sounds = {}
    def check_se(item, label):
        if 'se' in item and (not isinstance(item['se'], str) or item['se'] not in sounds):
            _issue(issues, f'{label}: 未登録または不正なSEが指定されています。')

    def check_event_audio(events, label):
        pending = [(events, label)]
        while pending:
            entries, parent = pending.pop()
            if not isinstance(entries, list):
                continue
            for ix, event in enumerate(entries):
                if not isinstance(event, dict) or event.get('type') != 'show':
                    continue
                spec = event.get('asset')
                if not isinstance(spec, dict) or not isinstance(spec.get('data'), dict):
                    continue
                data = spec['data']
                child = f'{parent}.events[{ix}].asset.data'
                check_se(data, child)
                pending.append((data.get('events'), child))

    def check_existing_show_events(item, ref, kind):
        # Validate reference-only events at every supported nesting depth.
        # The same root can be shared by multiple owners, but not duplicated
        # inside one owner's events. Embedded show still owns its own asset.
        pending = [(item, ref, kind, 0)]
        while pending:
            current, owner, owner_kind, depth = pending.pop()
            events = current.get('events', [])
            if not isinstance(events, list):
                continue
            seen = set()
            for ix, event in enumerate(events):
                if not isinstance(event, dict):
                    continue
                label = f'{owner}.events[{ix}]'
                if event.get('type') == SHOW_EXISTING_EVENT:
                    target = event.get('target')
                    if (owner_kind != 'toggle button' or set(event) != {'type', 'target'}
                            or not isinstance(target, str) or target not in refs or target == owner):
                        _issue(issues, f'{label}: 既存追加表示の対象が無効です。通常配置アセットを指定してください。')
                    elif target in seen:
                        _issue(issues, f'{label}: 既存追加表示の対象が重複しています: {target}')
                    else:
                        seen.add(target)
                elif event.get('type') == 'show' and depth < MAX_SHOW_DEPTH:
                    spec = event.get('asset')
                    if not isinstance(spec, dict):
                        continue
                    group, name, data = spec.get('group'), spec.get('name'), spec.get('data')
                    if group in (*VALID_WIDGETS, 'animation') and isinstance(name, str) and isinstance(data, dict):
                        child = f'animation.{name}' if group == 'animation' else f'ui.{group}.{name}'
                        pending.append((data, child, group, depth + 1))

    background = assets.get('background', {}) if isinstance(assets, dict) else {}
    if isinstance(background, dict):
        bg = background.get('main', {})
        if isinstance(bg, dict):
            button = bg.get('button')
            if button is not None:
                if not isinstance(button, dict) or set(button) - {'se','transition'}:
                    _issue(issues, '背景ボタンの設定形式が不正です。')
                else:
                    check_se(button, '背景ボタン')
                    validate_transition(button.get('transition'), '背景ボタン', issues)
    toggle_groups: dict[str, list[tuple[str, dict]]] = {}
    for ref, item in refs.items():
        kind = ref.split('.',2)[1] if ref.startswith('ui.') else 'animation'
        check_existing_show_events(item, ref, kind)
        if kind == 'toggle button':
            group_name = item.get('group')
            if group_name is not None:
                if not isinstance(group_name,str) or not SCENE_NAME.fullmatch(group_name):
                    _issue(issues, f'{ref}: 排他グループ名が不正です。')
                else:
                    toggle_groups.setdefault(group_name,[]).append((ref,item))
        if kind == 'animation' and item.get('se') is not None:
            if not isinstance(item['se'], str) or item['se'] not in sounds:
                _issue(issues, f'{ref}: 再生開始SEが登録されていません。')
        if kind == 'toggle button' and item.get('default', 'off') not in ('on', 'off'):
            _issue(issues, f'{ref}: トグルの初期状態はon/offが必要です。')
        if kind not in ('button','toggle button'):
            continue
        check_se(item, ref)
        check_event_audio(item.get('events'), ref)
        if kind == 'button':
            validate_transition(item.get('transition'), ref, issues)
        events = item.get('events', [])
        if not isinstance(events, list) or len(events) > MAX_EVENTS:
            _issue(issues, f'{ref}: イベントは500件以下の配列にしてください。')
            continue
        for ix, event in enumerate(events):
            label = f'{ref}.events[{ix}]'
            if not isinstance(event, dict):
                _issue(issues, f'{label}: イベントはオブジェクトが必要です。')
                continue
            event_type = event.get('type')
            if not isinstance(event_type, str):
                _issue(issues, f'{label}: イベント種別は文字列が必要です。')
                continue
            if event_type == SHOW_EXISTING_EVENT:
                continue  # Checked above, including nested event-owned assets.
            if event_type in SCROLL_EVENTS:
                group = event.get('group')
                target = groups.get(group) if isinstance(group, str) else None
                if set(event) != {'type','group'} or not isinstance(group, str) or group not in groups:
                    _issue(issues, f'{label}: スクロールグループ参照が不正です。')
                if kind == 'toggle button' and event_type != 'show_scroll_group':
                    _issue(issues, f'{label}: トグルのグループ操作は表示のみ対応です。')
                if isinstance(target, dict) and membership.get(ref) == group and event_type != 'hide_scroll_group':
                    _issue(issues, f'{label}: 自身を含むグループを表示・切替できません。')
            elif event_type == 'hide':
                if kind != 'toggle button' or set(event) != {'type','target'} or event.get('target') not in refs or event.get('target') == ref:
                    _issue(issues, f'{label}: 非表示対象が無効です。')
            elif event_type == 'show':
                spec = event.get('asset')
                if kind != 'toggle button' or set(event) != {'type','asset'} or not isinstance(spec,dict) or not {'group','name','data'}.issubset(spec) or spec.get('group') not in (*VALID_WIDGETS,'animation') or not isinstance(spec.get('data'),dict):
                    _issue(issues, f'{label}: 追加表示アセットの形式が不正です。')
            else:
                _issue(issues, f'{label}: 未対応のイベント種別です。')
    for group_name, members in toggle_groups.items():
        if len(members) < 2:
            _issue(issues, f'グループ {group_name}: 排他スイッチは2個以上必要です。')
        if sum(record.get('default') == 'on' for _, record in members) != 1:
            _issue(issues, f'グループ {group_name}: 初期ONのスイッチを1個にしてください。')
    buttons = [
        (ref, membership.get(ref), {'events': record['events']})
        for ref, record in scroll_refs.items()
        if ref.startswith('ui.button.') and record.get('events')
    ]
    if buttons and not issues:
        from .scene_logic import call
        try:
            for ref, reason in call('scroll-action-issues', [list(groups), buttons]):
                _issue(issues, f'{ref}: スクロールグループの操作設定が不正です。{reason}')
        except ValueError as error:
            _issue(issues, f'スクロールグループの操作設定を検証できませんでした。{error}')
    return issues
