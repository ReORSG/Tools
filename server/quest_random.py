"""Deterministic, validated Quest generation from local enemy sprite IDs.

The existing Quest schema is the output contract. Skill IDs are selected from the actual master within the requested ranges.
"""
from __future__ import annotations

import os
from pathlib import Path

from . import tools_core
from .quest_assets import enemy_assets
from .quest_item_master import ITEM_MASTER_PATH, load_item_master
from .quest_index import MAX_FILE_SIZE, QUEST_FOLDER, quest_index
from .storage import StorageError, safe_relative


def serialize_quest(document: dict) -> bytes:
    return tools_core.call('quest.serialize', {'document': document})['json'].encode('utf-8')


def _catalogs(root: Path, raw: dict) -> tuple[list[int], list[int], dict]:
    enemies = sorted({entry['id'] for entry in enemy_assets(root)['entries']})
    from .character_master import _read_skill_ids
    ranges = raw.get('ranges')
    needs_skills = isinstance(ranges, dict) and any(
        ranges.get(key) != [0, 0] for key in ('skill1', 'skill2'))
    skills = _read_skill_ids(root) if needs_skills else set()
    if skills is None:
        raise ValueError('Skill Master is required')
    item_path = raw.get('item_master_path')
    if item_path or raw.get('drop_rules') or raw.get('clear_rewards'):
        items = load_item_master(root, item_path or ITEM_MASTER_PATH)['items']
    else:
        items = {}
    return enemies, sorted(skills), items


def _plan(root: Path, raw: object) -> tuple[dict, list[int], dict, list[int]]:
    if not isinstance(raw, dict):
        raise ValueError('Quest generation configuration must be an object')
    pool, skills, items = _catalogs(root, raw)
    index = quest_index(root)
    entries = [{key: row[key] for key in ('id', 'path', 'size', 'sha256')} for row in index['items']]
    inputs = {'config': raw, 'entries': entries, 'revision': index['revision'],
              'enemy_ids': pool, 'skill_ids': skills, 'items': items}
    plan = tools_core.call('quest.preview', inputs)
    config = {'inputs': inputs, 'preview': plan}
    ids = [int(Path(path).stem) for path in plan['paths']]
    return config, pool, index, ids


def _pool_revision(pool: list[int], config: dict) -> str:
    return config['preview']['pool_revision']


def _generate(config: dict, enemy_ids: list[int], index: int) -> dict:
    if 'generated' not in config:
        inputs = config['inputs']
        config['generated'] = tools_core.call('quest.generate', {
            'config': inputs['config'], 'enemy_ids': enemy_ids, 'skill_ids': inputs['skill_ids'],
            'item_ids': [int(key) for key in inputs['items']],
        })
    return config['generated'][index]


def preview(root: Path, raw: object) -> dict:
    config, _, _, _ = _plan(root, raw)
    return config['preview']


def create(root: Path, raw: object, revision: object, pool_revision: object) -> dict:
    config, pool, index, ids = _plan(root, raw)
    if not isinstance(revision, str) or revision != index['revision']:
        raise StorageError('クエスト一覧が更新されています。生成結果を再確認してください。')
    if not isinstance(pool_revision, str) or pool_revision != _pool_revision(pool, config):
        raise StorageError('敵素材・Skill Master・アイテムCSVの候補が更新されています。生成結果を再確認してください。')
    # Validate *all* generated JSON before writing any file.
    prepared = []
    for i, ident in enumerate(ids):
        payload = serialize_quest(_generate(config, pool, i))
        if len(payload) > MAX_FILE_SIZE:
            raise ValueError(f'{ident}.jsonが最大ファイルサイズを超えます。')
        path = safe_relative(root, f'{QUEST_FOLDER}/{ident}.json')
        if path.exists() or path.is_symlink():
            raise StorageError(f'{path.name}は既に存在します。生成結果を再確認してください。')
        prepared.append((path, payload))
    folder = safe_relative(root, QUEST_FOLDER + '/.anchor').parent
    folder.mkdir(parents=True, exist_ok=True)
    created = []
    try:
        for path, payload in prepared:
            # Exclusive creation prevents overwriting files created externally
            # after the preview, even if the directory changes concurrently.
            with path.open('xb') as output:
                created.append(path)
                output.write(payload)
                output.flush()
                os.fsync(output.fileno())
    except OSError:
        for path in reversed(created):
            path.unlink(missing_ok=True)
        raise
    return {'created': [f'{QUEST_FOLDER}/{ident}.json' for ident in ids],
            'count': len(created), 'index': quest_index(root)}
