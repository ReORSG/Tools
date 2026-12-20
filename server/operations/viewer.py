from __future__ import annotations

from typing import TYPE_CHECKING
from pathlib import Path
from .. import bridge
from ..paths import scene_material_folder, scene_preview_material_path
from ..storage import read_bytes
from .parameters import _obj, _q, _require, _integer

if TYPE_CHECKING:
    from ..native_bridge import NativeBridge


def handle(session: NativeBridge, operation: str, query: dict[str, list[str]], data: object) -> object:
    root = session.base_dir
    if operation == '/api/viewer/folder':
        return scene_material_folder(root, _q(query, 'directory', 'assets'), 'viewer')
    if operation == '/api/audio/preview':
        path = _q(query, 'path')
        if _q(query, 'scene') == '1' and Path(path).suffix.lower() == '.hca':
            path = scene_preview_material_path(root, path)
        source = session._checked('audio', path, must_exist=True)
        from ..audio_preview import audio_preview
        return audio_preview(root, path, source, allow_hca=_q(query, 'allow_hca') == '1',
                             known_sha256=_q(query, 'known_sha256'))

    if operation == '/api/atlas/open':
        obj = _obj(data)
        path = obj.get('path', '')
        source = session._checked('viewer', path, must_exist=True)
        if source.suffix.lower() == '.exportjson':
            description = bridge.inspect_exportjson(source, root / 'assets')
            return {'kind': 'motion', 'armatures': description['armatures'],
                    'warnings': description['warnings'], 'references': [
                        {'type': item['type'], 'relative_path': item['relative_path']}
                        for item in description['references']]}
        return {**bridge.inspect_atlas(source), 'kind': 'atlas'}
    if operation == '/api/viewer/frame':
        from ..viewer_diagnostics import render_pose
        source = session._checked('viewer', _q(query, 'path'), must_exist=True)
        _require(source.suffix.lower() == '.exportjson', 'ExportJsonを指定してください。')
        def bool_param(name: str) -> bool:
            value = _q(query, name, '0')
            _require(value in ('0', '1'), '表示設定の形式が不正です。')
            return value == '1'
        return render_pose(source, root / 'assets', _q(query, 'armature'),
                           _q(query, 'motion'), _integer(_q(query, 'frame'), 'frame', 0),
                           bounds=bool_param('bounds'), flip_uv_x=bool_param('uv_x'),
                           flip_uv_y=bool_param('uv_y'), flip_screen_y=bool_param('screen_y'),
                           hair_layer=_q(query, 'hair', 'original'),
                           hidden_names=_q(query, 'hidden'))
    if operation == '/api/viewer/details':
        from ..viewer_diagnostics import inspect_pose
        source = session._checked('viewer', _q(query, 'path'), must_exist=True)
        _require(source.suffix.lower() == '.exportjson', 'ExportJsonを指定してください。')
        return inspect_pose(source, root / 'assets', _q(query, 'armature'),
                            _q(query, 'motion'), _integer(_q(query, 'frame'), 'frame', 0))
    if operation == '/api/viewer/export':
        from ..viewer_export import export_sprite, export_motion
        obj = _obj(data)
        kind = obj.get('kind')
        _require(kind in ('sprite', 'motion'), '書き出し形式が不正です。')
        source = session._checked('atlas' if kind == 'sprite' else 'viewer', obj.get('path', ''), must_exist=True)
        if kind == 'sprite':
            _require(source.suffix.lower() == '.plist', 'Spriteの書き出し元はplistです。')
            _require(set(obj) == {'kind', 'path', 'name'}, 'Spriteの書き出し設定が不正です。')
            return export_sprite(root, source, obj.get('name', ''))
        _require(source.suffix.lower() == '.exportjson', 'Motionの書き出し元はExportJsonです。')
        _require(set(obj).issubset({'kind', 'path', 'armature', 'motion', 'frame', 'options'}),
                 'Motionの書き出し設定が不正です。')
        _require(isinstance(obj.get('options', {}), dict), '表示設定の形式が不正です。')
        return export_motion(root, source, obj.get('armature'), obj.get('motion'),
                             obj.get('frame'), obj.get('options', {}))
    if operation == '/api/atlas/texture':
        source = session._checked('atlas', _q(query, 'path'), must_exist=True)
        return bridge.atlas_png(source)
    if operation == '/api/atlas/sprite':
        path, name = _q(query, 'path'), _q(query, 'name')
        source = session._checked('atlas', path, must_exist=True)
        return bridge.sprite_png(source, name)
    if operation == '/api/image':
        from .. import raster_bridge
        path = _q(query, 'path')
        session._checked('image', path, must_exist=True)
        image = raster_bridge.decode(read_bytes(root, path))
        return raster_bridge.encode_png(raster_bridge.resize(image, (1000, 800), cubic=True, thumbnail=True))

    raise ValueError('許可されていない操作です。')
