from __future__ import annotations

from typing import TYPE_CHECKING
from pathlib import Path
from ..paths import scene_material_folder, scene_preview_material_path
from .parameters import _obj, _q, _require

if TYPE_CHECKING:
    from ..native_bridge import NativeBridge


def handle(session: NativeBridge, operation: str, query: dict[str, list[str]], data: object) -> object:
    root = session.base_dir
    if operation == '/api/scene/folder':
        return scene_material_folder(root, _q(query, 'directory', 'assets'),
                                     _q(query, 'kind', 'image'))
    if operation == '/api/scene/preview-open':
        from ..scene_load_diagnostics import planned_resource_findings
        from ..scene_documents import read_preview_scene

        preview = read_preview_scene(root, _obj(data).get('name'))
        findings, readiness = planned_resource_findings(root, preview['data'], preview.pop('diagnostics'))
        return {**preview, 'findings': findings, 'resource_readiness': readiness}
    if operation == '/api/scene/window-defaults':
        from .. import scene_logic
        from ..scene_render import window_source_size
        entry = _obj(_obj(data).get('entry'))
        return scene_logic.call('window-conversion-defaults', {
            'entry': entry, 'texture': window_source_size(root, entry),
        })

    if operation == '/api/scene/convert-root':
        from .. import scene_logic
        obj = _obj(data)
        if obj.get('destination') == 'window':
            from ..scene_render import window_source_size
            source = obj.get('source')
            _require(isinstance(source, str) and source.startswith('ui.image.'),
                     '変換元の画像が不正です。')
            entry = _obj(obj['document']['assets']['ui']['image'][source[len('ui.image.'):]])
            obj = {**obj, 'texture': window_source_size(root, entry)}
        return scene_logic.call('convert-root', obj)

    if operation == '/api/scene/insert-root':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'document', 'reference', 'record'}, '追加の入力項目が不正です。')
        return scene_logic.call('insert-root', obj)
    if operation == '/api/scene/plan-show-image':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'references', 'previous', 'event_count', 'source'}, '追加表示の入力項目が不正です。')
        return scene_logic.call('plan-show-image', obj)
    if operation == '/api/scene/plan-event-layers':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'previous', 'draft'}, '追加表示のレイヤー入力項目が不正です。')
        return scene_logic.call('plan-event-layers', [obj['previous'], obj['draft']])
    if operation == '/api/scene/plan-reference-event':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'roots', 'owner', 'groups', 'events', 'type', 'target'},
                 'イベント追加の入力項目が不正です。')
        return scene_logic.call('plan-reference-event', obj)
    if operation == '/api/scene/edit-root-loading':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'document', 'reference', 'flag', 'enabled'}, '読み込み設定の入力項目が不正です。')
        return scene_logic.call('edit-root-loading', obj)
    if operation == '/api/scene/edit-audio-registration':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'document', 'kind', 'name', 'previous', 'file', 'critical', 'prefetch'},
                 '音声登録の入力項目が不正です。')
        return scene_logic.call('edit-audio-registration', obj)
    if operation == '/api/scene/insert-exclusive-toggles':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'document', 'group', 'prefix', 'count', 'initial', 'position', 'source'},
                 '排他トグル追加の入力項目が不正です。')
        return scene_logic.call('insert-exclusive-toggles', obj)
    if operation == '/api/scene/duplicate-root':
        from .. import scene_logic
        return scene_logic.call('duplicate-root', _obj(data))

    if operation == '/api/scene/paste-roots':
        from .. import scene_logic
        return scene_logic.call('paste-roots', _obj(data))

    if operation == '/api/scene/reorder-roots':
        from .. import scene_logic
        return scene_logic.call('reorder-roots', _obj(data))

    if operation == '/api/scene/bgm-preview':
        from .. import scene_logic
        from ..audio_preview import audio_preview
        obj = _obj(data)
        registry = _obj(obj.get('bgm'))
        names = list(registry)
        index = scene_logic.call('select-bgm', {'names': names, 'name': obj.get('name')})
        if index is None:
            return None
        entry = _obj(registry[names[index]])
        file = entry.get('file')
        _require(isinstance(file, str) and file.startswith('./assets/'),
                 'シーンBGMの素材パスが不正です。')
        path = file[2:]
        if Path(path).suffix.lower() == '.hca':
            path = scene_preview_material_path(root, path)
        playing = obj.get('playing')
        result = audio_preview(root, path, session._checked('audio', path, must_exist=True),
                               allow_hca=obj.get('allow_hca') is True,
                               known_sha256=playing if isinstance(playing, str) else '')
        if playing:
            retain = scene_logic.call('retain-bgm', {
                'playing': playing, 'candidate': result['sha256'],
            })
            return {**result, 'retain_bgm': retain}
        return result

    if operation in ('/api/scene/rename-asset', '/api/scene/rename-references'):
        from .. import scene_logic
        obj = _obj(data)
        typed = operation == '/api/scene/rename-asset'
        expected = {'source', 'name', 'document'} if typed else {'source', 'name', 'assets', 'references'}
        _require(set(obj) == expected, '名前変更の入力項目が不正です。')
        try:
            return scene_logic.call('rename-scene-asset' if typed else 'rename-references', obj)
        except ValueError as error:
            if str(error) == 'NameCollision':
                raise ValueError('同じ種別に同名の要素があります。') from error
            raise
    if operation == '/api/scene/delete-plan':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'entries'}, '削除計画の入力項目が不正です。')
        return scene_logic.call('delete-plan', obj)
    if operation == '/api/scene/delete-assets':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'document', 'selected', 'initial_choices'}, '削除計画の入力項目が不正です。')
        return scene_logic.call('delete-scene-assets', obj)
    if operation == '/api/scene/configure-toggle-group':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'toggles', 'members', 'group', 'initial'}, '排他トグル設定の入力項目が不正です。')
        return scene_logic.call('configure-toggle-group', obj)
    if operation == '/api/scene/set-toggle-initial':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'toggles', 'name', 'default'}, '初期トグル設定の入力項目が不正です。')
        return scene_logic.call('set-toggle-initial', obj)
    if operation == '/api/scene/edit-scroll-group':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'document', 'previous', 'replacement', 'settings'}, 'スクロール設定の入力項目が不正です。')
        return scene_logic.call('edit-scroll-group', obj)
    if operation == '/api/scene/scroll-event-plan':
        from .. import scene_logic
        obj = _obj(data)
        _require(set(obj) == {'previous', 'replacement', 'events'}, 'スクロールイベント更新の入力項目が不正です。')
        return scene_logic.call('scroll-event-plan', obj)
    if operation == '/api/scene/uv':
        from ..scene_uv import uv_action
        return uv_action(root, _obj(data))
    if operation == '/api/scene/animation-sheet':
        from ..scene_animation_batch import animation_sheet
        obj = _obj(data)
        _require(set(obj) == {'entry', 'start', 'count'}, 'Animationの連続フレーム要求が不正です。')
        return animation_sheet(root, _obj(obj['entry']), obj['start'], obj['count'])
    if operation == '/api/scene/text':
        from ..scene_text import text_raster
        obj = _obj(data)
        _require(set(obj) == {'label'}, 'テキストの描画要求が不正です。')
        return text_raster(root, _obj(obj['label']))
    if operation == '/api/scene/image':
        from ..scene_render import scene_image
        obj = _obj(data)
        return scene_image(root, obj.get('group'), obj.get('entry'),
                           obj.get('state', 'normal'), obj.get('frame', 0))
    if operation == '/api/scene/animation-info':
        from ..scene_render import scene_animation_info
        obj = _obj(data)
        return scene_animation_info(root, _obj(obj.get('entry')))
    raise ValueError('許可されていない操作です。')
