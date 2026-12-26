from __future__ import annotations

from typing import TYPE_CHECKING
from .. import bridge, quest_index
from .parameters import _obj, _q, _require, _integer

if TYPE_CHECKING:
    from ..native_bridge import NativeBridge


def handle(session: NativeBridge, operation: str, query: dict[str, list[str]], data: object) -> object:
    root = session.base_dir
    if operation.startswith('/api/quest-routes/'):
        from .. import quest_routes
        if operation == '/api/quest-routes/open':
            return quest_routes.open_editor(root)
        obj = _obj(data)
        if operation == '/api/quest-routes/import':
            _require(set(obj) == {'text', 'format'}, '取込パラメータが不正です。')
            return {'rows': quest_routes.import_rows(obj['text'], obj['format'])}
        if operation == '/api/quest-routes/validate':
            _require(set(obj) == {'rows', 'scene_sha256'}, '検証パラメータが不正です。')
            return quest_routes.validate(root, obj['rows'], obj['scene_sha256'])
        if operation == '/api/quest-routes/save':
            return quest_routes.save(root, obj)
    if operation == '/api/quest/index':
        return quest_index.quest_index(root)
    if operation == '/api/quest/title':
        obj = _obj(data)
        return quest_index.set_quest_title(root, quest_id=obj.get('id'),
                                           title=obj.get('title'), revision=obj.get('revision'))
    if operation == '/api/quest/reorder':
        obj = _obj(data)
        return quest_index.reorder_quests(root, ordered_paths=obj.get('ordered_paths'),
                                         revision=obj.get('revision'))
    if operation == '/api/quest/random/presets':
        from ..quest_random_presets import load
        return load(root)
    if operation == '/api/quest/random/presets/change':
        from ..quest_random_presets import change
        return change(root, _obj(data))
    if operation == '/api/quest/random/preview':
        from ..quest_random import preview
        return preview(root, _obj(data))
    if operation == '/api/quest/random/create':
        from ..quest_random import create
        obj = _obj(data)
        return create(root, obj.get('config'), obj.get('revision'), obj.get('pool_revision'))

    if operation == '/api/quest/json-check':
        text = _obj(data).get('text')
        _require(type(text) is str, 'Quest JSONのテキストが必要です。')
        from .. import tools_core
        return tools_core.call('quest.editor_json_check', {'content': text})
    if operation == '/api/quest/item-master-files':
        from ..quest_item_master import item_master_files
        return item_master_files(root)
    if operation == '/api/quest/item-master':
        from ..quest_item_master import load_item_master
        path = _q(query, 'path')
        return load_item_master(root, path or None)

    if operation == '/api/quest/enemies':
        from ..quest_assets import enemy_assets
        return enemy_assets(root)
    if operation == '/api/quest/speed-codes':
        from ..quest_assets import speed_codes
        return speed_codes(root)
    if operation == '/api/quest/references':
        obj = _obj(data)
        document = obj.get('document')
        _require(isinstance(document, dict), 'Questデータが必要です。')
        import re
        match = re.search(r'/([0-9]+)\.json$', str(obj.get('path', '')))
        quest_id = int(match.group(1)) if match else 0
        from ..quest_assets import quest_references
        return {'findings': quest_references(root, document, quest_id, obj.get('item_master_path'))}
    if operation == '/api/quest/drop-batch':
        from .. import tools_core
        obj = _obj(data)
        document = obj.get('document')
        _require(isinstance(document, dict), 'Questデータが必要です。')
        return tools_core.call('quest.editor_drop_batch', {
            'document': document, 'scope': obj.get('scope', 'wave'),
            'current_wave': obj.get('wave', ''), 'item_text': str(obj.get('item_id', '')),
            'percent_text': str(obj.get('percentage', '')), 'add_missing': obj.get('add_missing') is True,
            'count_text': str(obj.get('count', '1')), 'apply': obj.get('apply') is True,
        })

    if operation == '/api/quest/sprite':
        source = session._checked('motion', _q(query,'path'), must_exist=True)
        _require(source.suffix.lower() == '.exportjson', 'スプライト用ExportJsonを指定してください。')
        return bridge.preview_motion(source, root/'assets', _q(query,'armature'),
                                     _q(query,'motion'),
                                     _integer(_q(query,'frame'), 'frame', 0), 300, 300)
    raise ValueError('許可されていない操作です。')
