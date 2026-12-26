from __future__ import annotations

from typing import TYPE_CHECKING
from .parameters import _obj, _require

if TYPE_CHECKING:
    from ..native_bridge import NativeBridge


def handle(session: NativeBridge, operation: str, query: dict[str, list[str]], data: object) -> object:
    root = session.base_dir
    if operation.startswith('/api/master-effects/'):
        from .. import master_effect_dictionary as effect_dictionary
        obj = _obj(data)
        _require(set(obj) == ({'kind'} if operation.endswith('/open') else {'kind','rules','expected_sha256'}), '効果辞書の操作パラメータが不正です。')
        if operation == '/api/master-effects/open':
            return effect_dictionary.inspect(root, obj['kind'])
        if operation == '/api/master-effects/save':
            return effect_dictionary.save(root, obj['kind'], obj['rules'], obj['expected_sha256'])
    if operation.startswith('/api/master-csv/'):
        from .. import extra_masters
        obj = _obj(data)
        kind = obj.get('kind')
        if operation == '/api/master-csv/schema':
            return extra_masters.metadata(kind, root=root)
        if operation == '/api/master-csv/files':
            return extra_masters.files(root, kind)
        if operation == '/api/master-csv/open':
            return extra_masters.open_master(root, kind, obj.get('path'))
        if operation == '/api/master-csv/validate':
            return extra_masters.inspect(kind, obj.get('rows'), root=root)
        if operation == '/api/master-csv/description-preview':
            return extra_masters.analyze_descriptions(root, kind, obj.get('rows'), obj.get('dictionary_sha256'))
        if operation == '/api/master-csv/save':
            return extra_masters.save_master(root, kind, {'path': obj.get('path'), 'rows':obj.get('rows'),
                                                        'expected_sha256': obj.get('expected_sha256')})
    if operation.startswith('/api/character-master/'):
        from .. import character_master
        if operation == '/api/character-master/files':
            return character_master.master_files(root)
        obj = _obj(data)
        if operation == '/api/character-master/open':
            return character_master.open_master(root, obj.get('path'))
        if operation == '/api/character-master/validate':
            return character_master.inspect(root, obj.get('rows'))
        if operation == '/api/character-master/save':
            return character_master.save_master(root, obj)
        if operation == '/api/character-master/statistics':
            from .. import tools_core
            return tools_core.call('character.statistics', {'rows': obj.get('rows')})
        if operation == '/api/character-master/apply-id':
            from .. import tools_core
            return {'rows': tools_core.call('character.apply_id', obj)}
        if operation == '/api/character-master/preview':
            return character_master.preview(root, obj.get('id'))
    if operation.startswith('/api/gacha/'):
        from .. import gacha_tables
        if operation == '/api/gacha/list':
            return gacha_tables.list_tables(root)
        if operation == '/api/gacha/master-files':
            return gacha_tables.master_files(root)
        obj = _obj(data)
        if operation == '/api/gacha/master':
            master = gacha_tables.load_master(root, obj.get('path'))
            return {**master, 'names': gacha_tables.display_names(root, master['ids'])}
        if operation == '/api/gacha/open':
            return gacha_tables.read_table(root, obj.get('kind'), obj.get('id'))
        if operation == '/api/gacha/validate':
            return gacha_tables.prepare(root, obj.get('table'), obj.get('master_path'),
                                        obj.get('master_sha256'))[0]
        if operation == '/api/gacha/save':
            return gacha_tables.save_table(root, obj)
    raise ValueError('許可されていない操作です。')
