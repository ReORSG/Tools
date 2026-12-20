"""Ordered collection of Scene widget routes, audio references and toggle groups."""
from __future__ import annotations

from .. import scene_logic
from .contract import (
    MAX_EVENTS, MAX_SHOW_DEPTH, SCENE_NAME, SCROLL_EVENTS, SHOW_EXISTING_EVENT,
    VALID_WIDGETS, issue,
)


class EventChecks:
    def __init__(self, refs: dict, issues: list[dict]) -> None:
        self.refs = refs
        self.issues = issues
        self.effect_bindings: list[tuple[str, dict]] = []
        self.bindings: list[tuple[str, dict]] = []

    def check_se(self, item, label):
        if 'se' in item:
            self.effect_bindings.append((label, {'se': item['se']}))

    def check_event_audio(self, events, label):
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
                self.check_se(data, child)
                pending.append((data.get('events'), child))

    def check_widget_routes(self, item, ref, kind):
        # Validate reference-only events at every supported nesting depth.
        # The same root can be shared by multiple owners, but not duplicated
        # inside one owner's events. Embedded show still owns its own asset.
        pending = [(item, ref, kind, 0)]
        while pending:
            current, owner, owner_kind, depth = pending.pop()
            if 'transition' in current:
                if owner_kind == 'button':
                    self.bindings.append((owner, current['transition']))
                else:
                    issue(self.issues, f'{owner}: 遷移は通常ボタンに指定してください。')
            if owner_kind == 'button' and 'action' in current:
                issue(self.issues, f'{owner}: ActionはScene内に指定できません。')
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
                            or not isinstance(target, str) or target not in self.refs or target == owner):
                        issue(self.issues, f'{label}: 既存追加表示の対象が無効です。通常配置アセットを指定してください。')
                    elif target in seen:
                        issue(self.issues, f'{label}: 既存追加表示の対象が重複しています: {target}')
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


    def collect(self, assets: object, groups: dict, membership: dict) -> dict:
        background = assets.get('background', {}) if isinstance(assets, dict) else {}
        if isinstance(background, dict):
            bg = background.get('main', {})
            if isinstance(bg, dict):
                button = bg.get('button')
                if button is not None:
                    if not isinstance(button, dict) or set(button) - {'se','transition'}:
                        issue(self.issues, '背景ボタンの設定形式が不正です。')
                    else:
                        self.check_se(button, '背景ボタン')
                        if 'transition' in button:
                            self.bindings.append(('背景ボタン', button['transition']))
        toggle_groups: dict[str, list[tuple[str, dict]]] = {}
        for ref, item in self.refs.items():
            kind = ref.split('.',2)[1] if ref.startswith('ui.') else 'animation'
            self.check_widget_routes(item, ref, kind)
            if kind == 'toggle button':
                group_name = item.get('group')
                if group_name is not None:
                    if not isinstance(group_name,str) or not SCENE_NAME.fullmatch(group_name):
                        issue(self.issues, f'{ref}: 排他グループ名が不正です。')
                    else:
                        toggle_groups.setdefault(group_name,[]).append((ref,item))
            if kind == 'animation':
                self.check_se(item, ref)
            if kind == 'toggle button' and item.get('default', 'off') not in ('on', 'off'):
                issue(self.issues, f'{ref}: トグルの初期状態はon/offが必要です。')
            if kind not in ('button','toggle button'):
                continue
            self.check_se(item, ref)
            self.check_event_audio(item.get('events'), ref)
            events = item.get('events', [])
            if not isinstance(events, list) or len(events) > MAX_EVENTS:
                issue(self.issues, f'{ref}: イベントは500件以下の配列にしてください。')
                continue
            for ix, event in enumerate(events):
                label = f'{ref}.events[{ix}]'
                if not isinstance(event, dict):
                    issue(self.issues, f'{label}: イベントはオブジェクトが必要です。')
                    continue
                event_type = event.get('type')
                if not isinstance(event_type, str):
                    issue(self.issues, f'{label}: イベント種別は文字列が必要です。')
                    continue
                if event_type == SHOW_EXISTING_EVENT:
                    continue  # Checked above, including nested event-owned assets.
                if event_type in SCROLL_EVENTS:
                    group = event.get('group')
                    target = groups.get(group) if isinstance(group, str) else None
                    if set(event) != {'type','group'} or not isinstance(group, str) or group not in groups:
                        issue(self.issues, f'{label}: スクロールグループ参照が不正です。')
                    if kind == 'toggle button' and event_type != 'show_scroll_group':
                        issue(self.issues, f'{label}: トグルのグループ操作は表示のみ対応です。')
                    if isinstance(target, dict) and membership.get(ref) == group and event_type != 'hide_scroll_group':
                        issue(self.issues, f'{label}: 自身を含むグループを表示・切替できません。')
                elif event_type == 'hide':
                    if kind != 'toggle button' or set(event) != {'type','target'} or event.get('target') not in self.refs or event.get('target') == ref:
                        issue(self.issues, f'{label}: 非表示対象が無効です。')
                elif event_type == 'show':
                    spec = event.get('asset')
                    if kind != 'toggle button' or set(event) != {'type','asset'} or not isinstance(spec,dict) or not {'group','name','data'}.issubset(spec) or spec.get('group') not in (*VALID_WIDGETS,'animation') or not isinstance(spec.get('data'),dict):
                        issue(self.issues, f'{label}: 追加表示アセットの形式が不正です。')
                else:
                    issue(self.issues, f'{label}: 未対応のイベント種別です。')
        return toggle_groups

    def validate_audio(self, assets: object) -> None:
        sounds = assets.get('se', {}) if isinstance(assets, dict) else {}
        if not isinstance(sounds, dict):
            sounds = {}
        if self.effect_bindings:
            try:
                for label in scene_logic.call('effect-reference-issues', [list(sounds), self.effect_bindings]):
                    issue(self.issues, f'{label}: 未登録または不正なSEが指定されています。')
            except ValueError as error:
                issue(self.issues, f'SE参照を検証できませんでした。{error}')
