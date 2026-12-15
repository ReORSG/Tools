"""Named reusable generator conditions, separate from authored Quest JSON."""
from __future__ import annotations

from engines.json_encoding import compact_json_bytes

import json
from pathlib import Path

from .quest_random import prepare
from .storage import StorageError, atomic_write, read_bytes, safe_relative, sha256

FILE = 'out/.development_tool_suite/quest_random_presets.json'
MAX_PRESETS = 100
MAX_NAME = 80
MAX_FILE = 2 * 1024 * 1024
REQUIRED = frozenset({'wave_count', 'mode', 'min_count', 'max_count', 'enemy_ids',
                      'ranges', 'attributes', 'slots', 'drop_rules', 'drop_count'})
OPTIONAL = frozenset({'item_master_path', 'objecttype', 'animationeffect', 'bosstype', 'clear_rewards'})


def _name(value: object) -> str:
    if (type(value) is not str or not value.strip() or len(value.strip()) > MAX_NAME
            or any(ord(ch) < 32 or ord(ch) == 127 for ch in value)):
        raise ValueError(f'プリセット名は1～{MAX_NAME}文字（制御文字なし）で指定してください。')
    return value.strip()


def _conditions(root: Path, value: object, *, legacy: bool = False) -> dict:
    if type(value) is not dict or not REQUIRED <= value.keys() or value.keys() - REQUIRED - OPTIONAL:
        raise ValueError('プリセットの設定項目が不正です。')
    if not isinstance(value['enemy_ids'], list):
        raise ValueError('敵IDはリストで指定してください。')
    if 'item_master_path' in value and not isinstance(value['item_master_path'], str):
        raise ValueError('アイテムCSVのパスが不正です。')
    # Validate numeric and structural rules without requiring current assets.
    # Preview/create always verify the actual sprite IDs and selected item CSV.
    prepare(root, {**value, 'quest_count': 1, 'seed': 0}, verify_references=False, allow_legacy_items=legacy)
    return value


def load(root: Path) -> dict:
    target = safe_relative(root, FILE)
    if not target.exists():
        return {'presets': [], 'sha256': None}
    raw = read_bytes(root, FILE, MAX_FILE)
    document = json.loads(raw)
    if (type(document) is not dict or set(document) != {'version', 'presets'}
            or type(document['version']) is not int or document['version'] != 1
            or type(document['presets']) is not list or len(document['presets']) > MAX_PRESETS):
        raise ValueError('プリセットファイルの形式が不正です。')
    names = set()
    for row in document['presets']:
        if type(row) is not dict or set(row) != {'name', 'conditions'}:
            raise ValueError('プリセットの形式が不正です。')
        name = _name(row['name'])
        if name != row['name'] or name in names:
            raise ValueError('プリセット名が不正または重複しています。')
        names.add(name)
        _conditions(root, row['conditions'], legacy=True)
    return {'presets': document['presets'], 'sha256': sha256(raw)}


def change(root: Path, request: dict) -> dict:
    action = request.get('action')
    if action not in ('add', 'update', 'delete'):
        raise ValueError('プリセット操作が不正です。')
    required = {'action', 'name', 'expected_sha256'} | ({'conditions'} if action != 'delete' else set())
    optional = {'new_name'} if action == 'update' else set()
    if not required <= request.keys() or request.keys() - required - optional:
        raise ValueError('プリセット操作の項目が不正です。')
    name = _name(request['name'])
    new_name = _name(request['new_name']) if 'new_name' in request else name
    current = load(root)
    if current['sha256'] != request['expected_sha256']:
        raise StorageError('プリセットが外部で変更されました。再読込してください。')
    rows = current['presets']
    index = next((i for i, row in enumerate(rows) if row['name'] == name), None)
    if action == 'add':
        if index is not None:
            raise ValueError('同じ名前のプリセットがあります。更新する場合は上書きを選択してください。')
        if len(rows) >= MAX_PRESETS:
            raise ValueError(f'プリセットは最大{MAX_PRESETS}件です。')
        rows.append({'name': name, 'conditions': _conditions(root, request['conditions'])})
    else:
        if index is None:
            raise ValueError('対象のプリセットが見つかりません。')
        if action == 'delete':
            del rows[index]
        else:
            if any(i != index and row['name'] == new_name for i, row in enumerate(rows)):
                raise ValueError('同じ名前のプリセットがあります。別の名前を指定してください。')
            rows[index] = {'name': new_name, 'conditions': _conditions(root, request['conditions'])}
    content = compact_json_bytes({'version': 1, 'presets': rows})
    if len(content) > MAX_FILE:
        raise ValueError('プリセットの保存容量が上限を超えています。')
    saved = atomic_write(root, FILE, content, expected_hash=current['sha256'],
                         overwrite=current['sha256'] is not None)
    return {'presets': rows, 'sha256': saved['sha256'], 'backup': saved['backup']}
