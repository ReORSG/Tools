"""Native pywebview bridge with direct Python dispatch and no HTTP stack.

The embedded WebView may call only explicitly supported operations. Paths are
always validated against the fixed local asset/output directories.
"""
from __future__ import annotations

from engines.json_encoding import compact_json_bytes as _json_bytes
import base64
import json
import threading
from pathlib import Path
from urllib.parse import urlsplit, parse_qs
from . import bridge
from engines.quest.quest_core import QuestError
from .paths import FORMATION_CSV_PATH, prepare_directories, checked_path, files_for
from .storage import StorageError, read_bytes, safe_relative, replace_recovery
from .operations.parameters import _obj, _q, _require, _integer
from .operations import documents, masters, motion, publication, quest, scene, viewer


READ_OPERATIONS = frozenset({
    '/api/runtime/module', '/api/quest-routes/open', '/api/health', '/api/renderer/status', '/api/files', '/api/scene/folder', '/api/viewer/folder', '/api/draft', '/api/motion',
    '/api/motion/frame', '/api/motion/preview', '/api/atlas/sprite', '/api/atlas/texture', '/api/viewer/details', '/api/viewer/frame', '/api/image',
    '/api/quest/sprite', '/api/quest/enemies', '/api/quest/speed-codes', '/api/quest/index', '/api/quest/item-master', '/api/quest/item-master-files', '/api/quest/random/presets', '/api/audio/preview',
    '/api/demo/quest', '/api/demo/motion', '/api/gacha/list', '/api/gacha/master-files', '/api/character-master/files',
})
WRITE_OPERATIONS = frozenset({
    '/api/scene/preview-open',
    '/api/scene/window-defaults',
    '/api/scene/convert-root',
    '/api/scene/duplicate-root',
    '/api/scene/insert-root',
    '/api/scene/plan-show-image',
    '/api/scene/plan-event-layers',
    '/api/scene/plan-reference-event',
    '/api/scene/edit-root-loading',
    '/api/scene/set-toggle-initial',
    '/api/scene/edit-audio-registration',
    '/api/scene/insert-exclusive-toggles',
    '/api/scene/delete-assets',
    '/api/scene/edit-scroll-group',
    '/api/scene/paste-roots',
    '/api/scene/reorder-roots',
    '/api/scene/bgm-preview',
    '/api/quest-routes/import', '/api/quest-routes/validate', '/api/quest-routes/save', '/api/dictionary/preview', '/api/dictionary/generate', '/api/public-data/export',
    '/api/document/open', '/api/document/validate', '/api/document/save', '/api/quest/json-check',
    '/api/draft/save', '/api/draft/remove', '/api/motion/edit',
    '/api/motion/preset', '/api/motion/new', '/api/motion/load', '/api/motion/layout',
    '/api/motion/approve', '/api/motion/save', '/api/motion/export', '/api/viewer/export',
    '/api/gacha/master', '/api/gacha/open', '/api/gacha/validate', '/api/gacha/save', '/api/character-master/open', '/api/character-master/validate', '/api/character-master/save', '/api/character-master/preview', '/api/character-master/statistics', '/api/character-master/apply-id', '/api/master-csv/schema', '/api/master-csv/files', '/api/master-csv/open', '/api/master-csv/validate', '/api/master-csv/save', '/api/master-csv/description-preview', '/api/master-effects/open', '/api/master-effects/save',
    '/api/scene/rename-references', '/api/scene/rename-asset', '/api/scene/delete-plan', '/api/scene/configure-toggle-group', '/api/scene/scroll-event-plan', '/api/scene/image', '/api/scene/text', '/api/scene/animation-sheet', '/api/scene/uv', '/api/scene/animation-info', '/api/quest/drop-batch', '/api/quest/references', '/api/motion/inspect',
    '/api/motion/asset', '/api/atlas/open', '/api/quest/reorder', '/api/quest/title', '/api/quest/random/preview', '/api/quest/random/create', '/api/quest/random/presets/change',
})
MAX_BRIDGE_REQUEST = 12 * 1024 * 1024
MAX_BRIDGE_IMAGE = 96 * 1024 * 1024
MAX_BRIDGE_QUERY = 4096
MAX_PREFERENCES = 4096


class NativeBridge:
    def __init__(self, app_directory: Path | None = None) -> None:
        self.base_dir = prepare_directories(app_directory or Path(__file__).resolve().parents[1])
        self.motion_project = bridge.new_motion_project()
        self.motion_source: str | None = None
        self._request_lock = threading.RLock()
        self._window = None

    def _attach_window(self, window: object) -> None:
        self._window = window

    def _checked(self, category: str, path: str, *, writing: bool = False,
                 must_exist: bool = False) -> Path:
        return checked_path(self.base_dir, category, path,
                            writing=writing, must_exist=must_exist)

    def _settings(self, location: str, data: object, key: str, *, max_bytes: int) -> dict:
        target = safe_relative(self.base_dir, location)
        if data is None:
            if not target.is_file():
                return {'state': None} if key == 'formations' else {'last_tool': 'motion', 'scene_asset_directory': 'assets'}
            return json.loads(read_bytes(self.base_dir, location, max_bytes)) if key == 'last_tool' else {
                'state': json.loads(read_bytes(self.base_dir, location, max_bytes))
            }
        obj = _obj(data)
        if key == 'last_tool':
            allowed_tools = ('home', 'motion', 'formation', 'atlas', 'quest', 'quest_routes', 'scene', 'dictionary', 'gacha', 'character', 'skillmaster', 'abilitymaster', 'tacticsmaster', 'offline_itemmaster')
            _require(set(obj).issubset({'last_tool', 'scene_asset_directory'}) and bool(obj),
                     '表示設定の項目が不正です。')
            current = (json.loads(read_bytes(self.base_dir, location, max_bytes))
                       if target.is_file() else {'last_tool': 'motion', 'scene_asset_directory': 'assets'})
            if 'last_tool' in obj:
                _require(obj['last_tool'] in allowed_tools, '表示設定が不正です。')
                current['last_tool'] = obj['last_tool']
            if 'scene_asset_directory' in obj:
                directory = obj['scene_asset_directory']
                _require(isinstance(directory,str) and len(directory)<=400 and
                         directory.startswith('assets') and
                         (directory=='assets' or directory.startswith('assets/')) and
                         all(part not in ('', '.', '..') for part in directory.split('/')) and
                         '\\' not in directory and '\x00' not in directory,
                         '素材ディレクトリの指定が不正です。')
                current['scene_asset_directory'] = directory
            saved = {k:current[k] for k in ('last_tool','scene_asset_directory') if k in current}
        else:
            _require(isinstance(obj.get(key), list) and obj.get('version') is not None,
                     '編成の自動保存データが不正です。')
            saved = obj
        _require(len(_json_bytes(saved)) <= max_bytes, '自動保存容量が上限を超えています。')
        replace_recovery(self.base_dir, location, _json_bytes(saved))
        return {'saved': True}

    def request(self, path: str, data: object = None) -> dict:
        """Return {ok, data} or {ok:false,detail}; images are PNG data URIs."""
        if not isinstance(path, str) or len(path) > MAX_BRIDGE_QUERY:
            return {'ok': False, 'detail': '操作先の指定が不正です。'}
        parts = urlsplit(path)
        if parts.scheme or parts.netloc or parts.fragment or not parts.path.startswith('/api/'):
            return {'ok': False, 'detail': '許可されていない操作です。'}
        try:
            query = parse_qs(parts.query, keep_blank_values=True, max_num_fields=24)
        except ValueError:
            return {'ok': False, 'detail': 'パラメータの形式が不正です。'}
        operation = parts.path
        special = ('/api/ui/preferences', '/api/formation/autosave', '/api/system/stop')
        if operation not in special and operation not in (READ_OPERATIONS if data is None else WRITE_OPERATIONS):
            return {'ok': False, 'detail': '許可されていない操作です。'}
        if data is not None:
            try:
                encoded = json.dumps(data, ensure_ascii=False, allow_nan=False).encode('utf-8')
            except (TypeError, ValueError, OverflowError):
                return {'ok': False, 'detail': '入力データの形式が不正です。'}
            if len(encoded) > MAX_BRIDGE_REQUEST:
                if operation in ('/api/scene/rename-asset', '/api/scene/delete-assets', '/api/scene/edit-scroll-group'):
                    # Large drafts can still submit a smaller reference plan.
                    return {'ok': True, 'data': None}
                return {'ok': False, 'detail': '入力データが大きすぎます。'}
        try:
            from contextlib import nullcontext
            independent = operation in ('/api/scene/image', '/api/scene/text', '/api/scene/animation-sheet',
                                        '/api/scene/animation-info', '/api/files', '/api/scene/folder', '/api/viewer/folder')
            with (nullcontext() if independent else self._request_lock):
                if operation == '/api/ui/preferences':
                    result = self._settings('out/.development_tool_suite/ui_preferences.json', data,
                                            'last_tool', max_bytes=MAX_PREFERENCES)
                elif operation == '/api/formation/autosave':
                    result = self._settings('out/.development_tool_suite/formation_state.json', data,
                                            'formations', max_bytes=4 * 1024 * 1024)
                elif operation == '/api/system/stop':
                    _require(data is not None and self._window is not None, '終了操作を利用できません。')
                    threading.Timer(0.15, self._window.destroy).start()
                    result = {'stopping': True}
                else:
                    result = self._dispatch(operation, query, data)
            if isinstance(result, bytes):
                _require(len(result) <= MAX_BRIDGE_IMAGE, 'プレビュー画像が大きすぎます。')
                result = 'data:image/png;base64,' + base64.b64encode(result).decode('ascii')
            return {'ok': True, 'data': result}
        except (ValueError, StorageError, OSError, KeyError, TypeError, OverflowError, QuestError) as exc:
            return {'ok': False, 'detail': str(exc)}
        except Exception:
            return {'ok': False, 'detail': 'Python側の処理に失敗しました。'}

    def _dispatch(self, operation: str, query: dict[str, list[str]], data: object) -> object:
        root = self.base_dir
        if operation == '/api/runtime/module':
            from .preview_wasm import module_chunk
            return module_chunk(_q(query, 'name'), _integer(_q(query, 'offset'), 'offset', 0))
        if operation == '/api/renderer/status':
            from . import gpu_preview
            return gpu_preview.status()
        if operation == '/api/health':
            return {'status': 'ok', 'offline': True,
                    'tools': ['motion', 'formation', 'atlas', 'quest', 'quest_routes', 'scene', 'dictionary', 'gacha', 'character', 'skillmaster', 'abilitymaster', 'tacticsmaster', 'offline_itemmaster'],
                    'paths': {'assets': './assets/', 'out': './out/',
                              'scene': './out/scene/', 'quest': './out/quest/',
                              'formation': './' + FORMATION_CSV_PATH, 'gacha': './assets/gacha/'}}

        if operation == '/api/files':
            return {'files': files_for(root, _q(query, 'kind', 'quest'))}
        domain = operation.split('/', 3)[2]
        if domain in ('master-effects', 'master-csv', 'character-master', 'gacha'):
            return masters.handle(self, operation, query, data)
        if domain in ('quest', 'quest-routes'):
            return quest.handle(self, operation, query, data)
        if domain in ('public-data', 'dictionary'):
            return publication.handle(self, operation, query, data)
        if domain in ('document', 'draft'):
            return documents.handle(self, operation, query, data)
        if domain == 'motion':
            return motion.handle(self, operation, query, data)
        if domain == 'scene':
            return scene.handle(self, operation, query, data)
        if domain in ('atlas', 'viewer', 'audio', 'image'):
            return viewer.handle(self, operation, query, data)
        if operation == '/api/demo/quest':
            filename = Path(__file__).resolve().parents[1] / 'tests/fixtures/quest/101.json'
            return {'data': bridge.parse_json(filename.read_bytes()),
                    'path': 'out/quest/quest_demo.json', 'sha256': None, 'demo': True}
        if operation == '/api/demo/motion':
            return bridge.motion_summary(self.motion_project)
        raise ValueError('許可されていない操作です。')

    def _close(self) -> None:
        """Release native preview resources before the process exits."""
        self._window = None
        from . import gpu_preview, scene_logic, storage_bridge
        gpu_preview.close()
        scene_logic.close_preview_worker()
        storage_bridge.close_hash_worker()
