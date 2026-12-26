"""Check viewport geometry and resolve ownership before checking actions."""
from __future__ import annotations

import math

from .. import scene_logic
from .contract import SCENE_NAME, SCROLL_CENTER_LIMIT, issue


def membership_for(groups: dict, scroll_refs: dict, issues: list[dict]) -> dict:
    membership = {}
    sizes = []
    member_lists = []
    for name, record in groups.items():
        if not isinstance(name, str) or not SCENE_NAME.fullmatch(name) or not isinstance(record, dict):
            issue(issues, f'スクロールグループ {name}: 名前または設定が不正です。')
            continue
        required = {'px','py','width','height','scroll_x','scroll_y','members'}
        if set(record) != required:
            issue(issues, f'{name}: グループ設定のキーが不足または過剰です。')
            continue
        for key in ('px','py'):
            v = record[key]
            if type(v) not in (int,float) or not -SCROLL_CENTER_LIMIT <= v <= SCROLL_CENTER_LIMIT:
                issue(issues, f'{name}: {key}は±{SCROLL_CENTER_LIMIT}の範囲で指定してください。')
        dimensions = [record['width'], record['height']]
        if all(type(value) in (int, float) and math.isfinite(value) for value in dimensions):
            sizes.append((name, dimensions))
        else:
            issue(issues, f'{name}: 幅・高さは有限数が必要です。')
        if type(record['scroll_x']) is not bool or type(record['scroll_y']) is not bool:
            issue(issues, f'{name}: scroll_x/scroll_yは真偽値が必要です。')
        members = record['members']
        if not isinstance(members, list) or any(not isinstance(ref,str) for ref in members):
            issue(issues, f'{name}: membersはアセット参照の配列が必要です。')
            continue
        member_lists.append((name, members))
    if sizes or member_lists:
        checked = scene_logic.call('scroll-config-checks', [sizes, list(scroll_refs), member_lists])
        for name in checked['invalid_sizes']:
            issue(issues, f'{name}: 幅は1〜7680、高さは1〜4320で指定してください。')
        if checked['membership'] is not None:
            membership = checked['membership']
        else:
            # Retain each offending reference in draft diagnostics.
            for name, members in member_lists:
                if len(members) != len(set(members)):
                    issue(issues, f'{name}: membersが重複しています。')
                for ref in dict.fromkeys(members):
                    if ref not in scroll_refs:
                        issue(issues, f'{name}: 対象アセットがありません: {ref}')
                    if ref in membership:
                        issue(issues, f'{name}: 1要素を複数のグループに入れることはできません: {ref}')
                    membership.setdefault(ref, name)
    return membership


def check_actions(groups: dict, scroll_refs: dict, membership: dict, issues: list[dict]) -> None:
    buttons = [
        (ref, membership.get(ref), {'events': record['events']})
        for ref, record in scroll_refs.items()
        if ref.startswith('ui.button.') and record.get('events')
    ]
    if buttons and not issues:
        try:
            for ref, reason in scene_logic.call('scroll-action-issues', [list(groups), buttons]):
                issue(issues, f'{ref}: スクロールグループの操作設定が不正です。{reason}')
        except ValueError as error:
            issue(issues, f'スクロールグループの操作設定を検証できませんでした。{error}')
