"""Native pywebview bridge with direct Python dispatch and no HTTP stack.

The embedded WebView may call only explicitly supported operations. Paths are
always validated against the fixed local asset/output directories.
"""
from __future__ import annotations

from engines.json_encoding import compact_json_bytes as _json_bytes

import base64
import copy
import io
import json
import threading
from pathlib import Path
from urllib.parse import urlsplit, parse_qs

from . import bridge, asset_dictionary, quest_index
from engines.quest.quest_core import QuestError
from .drafts import save_draft, load_draft, delete_draft
from .formation_csv import normalize_studio_csv
from .paths import (FORMATION_CSV_PATH, prepare_directories, checked_path, files_for,
                    scene_material_folder, scene_preview_material_path)
from .storage import StorageError, MAX_READ, atomic_write, read_bytes, safe_relative, sha256

READ_OPERATIONS = frozenset({
    '/api/quest-routes/open', '/api/health', '/api/renderer/status', '/api/files', '/api/scene/folder', '/api/viewer/folder', '/api/draft', '/api/motion',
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
    '/api/scene/source-migration', '/api/scene/rename-references', '/api/scene/rename-asset', '/api/scene/delete-plan', '/api/scene/configure-toggle-group', '/api/scene/scroll-event-plan', '/api/scene/image', '/api/scene/text', '/api/scene/animation-sheet', '/api/scene/uv', '/api/scene/animation-info', '/api/quest/drop-batch', '/api/quest/references', '/api/motion/inspect',
    '/api/motion/asset', '/api/atlas/open', '/api/quest/reorder', '/api/quest/title', '/api/quest/random/preview', '/api/quest/random/create', '/api/quest/random/presets/change',
})
MAX_BRIDGE_REQUEST = 12 * 1024 * 1024
MAX_BRIDGE_IMAGE = 96 * 1024 * 1024
MAX_BRIDGE_QUERY = 4096
MAX_PREFERENCES = 4096


def _require(value: bool, message: str) -> None:
    if not value:
        raise ValueError(message)


def _obj(value: object) -> dict:
    _require(isinstance(value, dict), '入力データの形式が不正です。')
    return value


def _q(query: dict[str, list[str]], key: str, default: str = '') -> str:
    values = query.get(key, [])
    _require(len(values) <= 1, 'パラメータが重複しています。')
    return values[0] if values else default


def _integer(value: str, label: str, default: int) -> int:
    if not value:
        return default
    try:
        return int(value)
    except (ValueError, TypeError) as exc:
        raise ValueError(f'{label}には整数を指定してください。') from exc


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
        from engines.motion import core as motion_core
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
        target.parent.mkdir(parents=True, exist_ok=True)
        motion_core.atomic_json_save(saved, target)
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
        if operation == '/api/renderer/status':
            from . import gpu_preview
            return gpu_preview.status()
        if operation == '/api/health':
            return {'status': 'ok', 'offline': True,
                    'tools': ['motion', 'formation', 'atlas', 'quest', 'quest_routes', 'scene', 'dictionary', 'gacha', 'character', 'skillmaster', 'abilitymaster', 'tacticsmaster', 'offline_itemmaster'],
                    'paths': {'assets': './assets/', 'out': './out/',
                              'scene': './out/scene/', 'quest': './out/quest/',
                              'formation': './' + FORMATION_CSV_PATH, 'gacha': './assets/gacha/'}}

        if operation.startswith('/api/master-effects/'):
            from . import master_effect_dictionary as effect_dictionary
            obj = _obj(data)
            _require(set(obj) == ({'kind'} if operation.endswith('/open') else {'kind','rules','expected_sha256'}), '効果辞書の操作パラメータが不正です。')
            if operation == '/api/master-effects/open':
                return effect_dictionary.inspect(root, obj['kind'])
            if operation == '/api/master-effects/save':
                return effect_dictionary.save(root, obj['kind'], obj['rules'], obj['expected_sha256'])
        if operation.startswith('/api/master-csv/'):
            from . import extra_masters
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
            from . import character_master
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
                from . import tools_core
                return tools_core.call('character.statistics', {'rows': obj.get('rows')})
            if operation == '/api/character-master/apply-id':
                from . import tools_core
                return {'rows': tools_core.call('character.apply_id', obj)}
            if operation == '/api/character-master/preview':
                return character_master.preview(root, obj.get('id'))
        if operation.startswith('/api/gacha/'):
            from . import gacha_tables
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
        if operation == '/api/files':
            return {'files': files_for(root, _q(query, 'kind', 'quest'))}
        if operation == '/api/scene/folder':
            return scene_material_folder(root, _q(query, 'directory', 'assets'),
                                         _q(query, 'kind', 'image'))
        if operation == '/api/viewer/folder':
            return scene_material_folder(root, _q(query, 'directory', 'assets'), 'viewer')
        if operation.startswith('/api/quest-routes/'):
            from . import quest_routes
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
        if operation == '/api/public-data/export':
            from .public_data import export
            import re
            obj = _obj(data)
            name = obj.get('filename')
            _require(isinstance(name, str) and re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_-]{0,79}\.zip', name) is not None,
                     '出力ファイル名は半角英数字・_・-のZIP名を指定してください。')
            for key in ('include_quests', 'include_gacha'):
                _require(type(obj.get(key)) is bool, '出力対象の指定が不正です。')
            _require('rewards' not in obj, '固定報酬はQuest内clear_rewardsで設定してください。')
            include_dictionaries = obj.get('include_dictionaries', False)
            _require(type(include_dictionaries) is bool, '辞書出力の指定が不正です。')
            relative = 'exports/' + name
            target = safe_relative(root, relative)
            target.parent.mkdir(parents=True, exist_ok=True)
            count = export(root, target, include_quests=obj['include_quests'], include_gacha=obj['include_gacha'], include_dictionaries=include_dictionaries)
            return {'path': relative, 'files': count}
        if operation == '/api/quest/random/presets':
            from .quest_random_presets import load
            return load(root)
        if operation == '/api/quest/random/presets/change':
            from .quest_random_presets import change
            return change(root, _obj(data))
        if operation == '/api/quest/random/preview':
            from .quest_random import preview
            return preview(root, _obj(data))
        if operation == '/api/quest/random/create':
            from .quest_random import create
            obj = _obj(data)
            return create(root, obj.get('config'), obj.get('revision'), obj.get('pool_revision'))

        if operation == '/api/dictionary/preview':
            return asset_dictionary.preview(root)
        if operation == '/api/dictionary/generate':
            obj = _obj(data)
            _require(obj.get('confirmation') == 'replace_generated_dictionaries', '辞書の生成を確認してください。')
            expected = obj.get('expected_sha256')
            _require(isinstance(expected, dict) and all(
                isinstance(key, str) and (value is None or (isinstance(value, str) and len(value) == 64))
                for key, value in expected.items()), '更新対象の確認情報が不正です。')
            return asset_dictionary.generate(root, expected)

        if operation == '/api/quest/json-check':
            text = _obj(data).get('text')
            _require(type(text) is str, 'Quest JSONのテキストが必要です。')
            parsed = bridge.quest_core.parse_json_bytes(text.encode('utf-8'))
            _require(type(parsed) is dict, '最上位のJSONオブジェクトが必要です。')
            invalid = next(bridge.quest_core.invalid_reward_count_entries(parsed), None)
            if invalid is not None:
                raise ValueError(f'{invalid[0]}: 個数は1～{bridge.quest_core.MAX_AMOUNT}の正確なJSON整数です。')
            for pointer, row, key in bridge.quest_core.integer_field_entries(parsed):
                if row[key] is None or isinstance(row[key], bridge.quest_core.Decimal):
                    raise ValueError(f'{pointer}: nullではなくJSON整数または有効なSkill参照が必要です。')
            return {'valid': True}
        if operation == '/api/scene/preview-open':
            from .scene_load_diagnostics import planned_resource_findings
            from .scene_migration import read_preview_scene

            preview = read_preview_scene(root, _obj(data).get('name'))
            findings, readiness = planned_resource_findings(root, preview['data'], preview.pop('diagnostics'))
            return {**preview, 'findings': findings, 'resource_readiness': readiness}
        if operation == '/api/document/open':
            obj = _obj(data)
            tool, path = obj.get('tool'), obj.get('path')
            _require(tool in ('quest', 'scene', 'formation'), '対象ツールが不正です。')
            self._checked(tool, path, must_exist=True)
            source = read_bytes(root, path, MAX_READ)
            if tool == 'formation':
                try:
                    decoded = source.decode('utf-8-sig')
                except UnicodeDecodeError as exc:
                    raise ValueError('Formation CSVはUTF-8（BOMあり・なし）である必要があります。') from exc
                # Report structural problems at open time with the offending row/column.
                normalize_studio_csv(decoded)
                return {'path': path, 'sha256': sha256(source), 'csv': decoded}
            parsed = bridge.parse_json(source)
            if tool == 'quest':
                parsed = bridge.quest_from_bytes(source)
                # Keep invalid numeric counts repairable without silently rounding
                # them into valid JavaScript integers. The raw file is untouched.
                for _, entry in bridge.quest_core.invalid_reward_count_entries(parsed):
                    if type(entry['count']) in (int, bridge.quest_core.Decimal):
                        entry['count'] = str(entry['count'])
                for _, row, key in bridge.quest_core.integer_field_entries(parsed):
                    if isinstance(row[key], bridge.quest_core.Decimal):
                        # Preserve an invalid numeric token as an invalid editing string.
                        # Skill values are strings in editing data, so add a visible decimal
                        # marker when scientific notation has already become an integer.
                        text = str(row[key])
                        row[key] = text if '.' in text or 'e' in text.lower() else text + '.0'
                normalized = bridge.quest_core.serialize_quest(parsed, validate=False)
                parsed = json.loads(normalized)
                findings = [{'severity': issue.severity, 'message': issue.message, 'path': issue.path}
                            for issue in bridge.quest_core.validate_quest(bridge.quest_from_bytes(source))]
            else:
                from .scene_migration import upgrade_scene
                parsed, migrated = upgrade_scene(parsed, original_json=source)
                findings = bridge.validate_scene(parsed)
                from .scene_uv import document_uv_errors
                findings += [{'severity': 'error', 'message': msg} for msg in document_uv_errors(root, parsed)]
                from .scene_text import document_text_resource_errors
                findings += [{'severity': 'error', 'message': msg} for msg in document_text_resource_errors(root, parsed)]
                if migrated and not any(f['severity'] == 'error' for f in findings):
                    # Keep a byte-for-byte backup and respect concurrent file edits.
                    result = atomic_write(root, path, _json_bytes(parsed),
                                          expected_hash=sha256(source), overwrite=True)
                    source_hash = result['sha256']
                else:
                    source_hash = sha256(source)
                    if migrated:
                        findings.append({'severity': 'warning',
                                         'message': 'Version 1の構造に問題があり、自動更新を保存できませんでした。'})
            return {'path': path, 'sha256': source_hash if tool == 'scene' else sha256(source),
                    'data': parsed, 'findings': findings,
                    'migrated_from': 1 if tool == 'scene' and migrated else None,
                    'entries': bridge.scene_entries(parsed) if tool == 'scene' else []}

        if operation == '/api/document/validate':
            obj = _obj(data)
            tool, doc = obj.get('tool'), obj.get('data') or {}
            if tool == 'quest':
                _, findings = bridge.quest_serialize(doc)
                if not any(f['severity'] == 'error' for f in findings):
                    from .quest_assets import quest_references
                    findings += quest_references(root, doc, 0)
            elif tool == 'scene':
                findings = bridge.validate_scene(doc)
                from .scene_uv import document_uv_errors
                findings += [{'severity': 'error', 'message': msg} for msg in document_uv_errors(root, doc)]
                from .scene_text import document_text_resource_errors
                findings += [{'severity': 'error', 'message': msg} for msg in document_text_resource_errors(root, doc)]
                if not any(f['severity'] == 'error' for f in findings):
                    from .scene_load_diagnostics import resource_findings
                    findings += resource_findings(root, doc)
            else:
                raise ValueError('対象ツールが不正です。')
            return {'findings': findings, 'valid': not any(f['severity'] == 'error' for f in findings)}

        if operation == '/api/document/save':
            obj = _obj(data)
            tool, path = obj.get('tool'), obj.get('path')
            self._checked(tool, path, writing=True)
            if tool == 'quest':
                encoded, findings = bridge.quest_serialize(obj.get('data') or {})
                errors = [f for f in findings if f['severity'] == 'error']
                _require(not errors, 'Questの検証に失敗しました。' + (' '+errors[0]['path']+': '+errors[0]['message'] if errors else ''))
                _require(path.lower().endswith('.json'), 'Questの保存先は.jsonが必要です。')
            elif tool == 'scene':
                findings = bridge.validate_scene(obj.get('data') or {})
                from .scene_uv import document_uv_errors
                findings += [{'severity': 'error', 'message': msg} for msg in document_uv_errors(root, obj.get('data') or {})]
                from .scene_text import document_text_resource_errors
                findings += [{'severity': 'error', 'message': msg} for msg in document_text_resource_errors(root, obj.get('data') or {})]
                errors = [f for f in findings if f['severity'] == 'error']
                _require(not errors, 'Sceneの検証に失敗しました。' + (' ' + errors[0]['message'] if errors else ''))
                _require(path.lower().endswith('.json'), 'Sceneの保存先は.jsonが必要です。')
                from .scene_documents import save_scene_document
                return save_scene_document(root, path, obj['data'],
                                           expected_hash=obj.get('expected_sha256'),
                                           overwrite=bool(obj.get('overwrite', False)))
            elif tool == 'formation':
                _require(isinstance(obj.get('csv'), str), 'CSVが必要です。')
                _require(path.lower().endswith('.csv'), 'CSVの保存先を指定してください。')
                encoded = normalize_studio_csv(obj['csv'])
            else:
                raise ValueError('対象ツールが不正です。')
            return atomic_write(root, path, encoded, expected_hash=obj.get('expected_sha256'),
                                overwrite=bool(obj.get('overwrite', False)))

        if operation == '/api/draft/save':
            obj = _obj(data)
            tool, path = obj.get('tool'), obj.get('path')
            _require(tool in ('quest', 'scene') and isinstance(obj.get('data'), dict),
                     '下書きのツール種類またはデータが不正です。')
            self._checked(tool, path, writing=True)
            return {'draft': save_draft(root / 'out', tool, path, obj['data'], obj.get('source_sha256'))}
        if operation == '/api/draft':
            tool, path = _q(query, 'tool'), _q(query, 'path')
            _require(tool in ('quest', 'scene'), '対象ツールが不正です。')
            self._checked(tool, path, writing=True)
            return {'draft': load_draft(root / 'out', tool, path)}
        if operation == '/api/draft/remove':
            obj = _obj(data)
            tool, path = obj.get('tool'), obj.get('path')
            _require(tool in ('quest', 'scene'), '対象ツールが不正です。')
            self._checked(tool, path, writing=True)
            delete_draft(root / 'out', tool, path)
            return {'removed': True}

        if operation == '/api/motion':
            summary = bridge.motion_summary(self.motion_project, _q(query, 'key', 'normal_attack'),
                                            _q(query, 'character_id'))
            summary['preview_source'] = self.motion_source
            return summary
        if operation == '/api/motion/edit':
            obj = _obj(data)
            return bridge.update_motion(self.motion_project, obj['key'], obj.get('character_id', ''),
                                        obj['sequence'], obj['markers'])
        if operation == '/api/motion/preset':
            obj = _obj(data)
            bridge.presets.add_preset(self.motion_project, obj.get('key', ''),
                                      clone_from=obj.get('clone_from', 'normal_attack'))
            return bridge.motion_summary(self.motion_project, obj.get('key', ''))
        if operation == '/api/motion/new':
            self.motion_project = bridge.new_motion_project()
            self.motion_source = None
            return bridge.motion_summary(self.motion_project)
        if operation == '/api/motion/load':
            obj = _obj(data)
            path = obj.get('path', '')
            self._checked('project', path, must_exist=True)
            content = read_bytes(root, path, MAX_READ)
            project = bridge.parse_json(content)
            _require(project.get('kind') == 'battle_motion_timing_project'
                     and project.get('schema_version') == 1
                     and 'base_presets' in project,
                     '対応する共通Preset形式のモーションプロジェクトが必要です。')
            bridge.presets.ensure_library(project)
            issues = bridge.presets.validate_library(project)
            _require(not issues, 'プロジェクトを検証できません:\n' + '\n'.join(issues[:8]))
            self.motion_project = project
            summary = bridge.motion_summary(project)
            summary.update({'sha256': sha256(content), 'path': path})
            return summary
        if operation == '/api/motion/approve':
            obj = _obj(data)
            _require(obj.get('confirmation') == 'adopt_current_timing', '採用操作の明示確認が必要です。')
            key, cid, note = obj.get('key', ''), obj.get('character_id', ''), obj.get('note', '')
            _require(isinstance(note, str) and len(note) <= 2000,
                     '採用根拠メモを2000文字以内で入力してください。')
            project = copy.deepcopy(self.motion_project)
            _require(key in project['base_presets'], 'Presetがありません。')
            if cid:
                bridge.presets.validate_character_id(cid)
                bridge.presets.activate_preview(project, key, cid)
                project['sequences'][0]['approved'] = True
                for marker in project['markers']:
                    marker['approved'] = True
                    if marker.get('type') != 'annotation':
                        marker['evidence_status'] = 'adopted'
                bridge.presets.commit_preview(project)
            else:
                base = project['base_presets'][key]
                base['approved'] = True
                for marker in base['markers']:
                    marker['approved'] = True
                    if marker.get('type') != 'annotation':
                        marker['evidence_status'] = 'adopted'
            issues = bridge.presets.validate_library(project)
            _require(not issues, '参照検証に失敗しました:\n' + '\n'.join(issues[:8]))
            evidence = project.setdefault('source_evidence', {})
            evidence.setdefault('adoption_notes', []).append({
                'preset_key': key, 'character_id': cid, 'note': note,
                'status': 'adopted_by_user',
            })
            self.motion_project = project
            return bridge.motion_summary(project, key, cid)
        if operation == '/api/motion/save':
            obj = _obj(data)
            project = bridge.presets.project_for_storage(self.motion_project)
            issues = bridge.presets.validate_library(project)
            _require(not issues, '保存前の検証に失敗しました:\n' + '\n'.join(issues[:8]))
            path = obj.get('path', 'out/battle_motion_project.bmtproj.json')
            _require(path.endswith('.bmtproj.json'), '保存先は.bmtproj.jsonとしてください。')
            self._checked('motion', path, writing=True)
            return atomic_write(root, path, _json_bytes(project), expected_hash=obj.get('expected_sha256'),
                                overwrite=bool(obj.get('overwrite', False)))
        if operation == '/api/motion/export':
            obj = _obj(data)
            export = bridge.presets.export_library(self.motion_project)
            path = obj.get('path', 'out/battle_motion_timing.json')
            _require(path.endswith('.json'), 'JSONとして保存してください。')
            self._checked('motion', path, writing=True)
            return atomic_write(root, path, _json_bytes(export), expected_hash=obj.get('expected_sha256'),
                                overwrite=bool(obj.get('overwrite', False)))
        if operation == '/api/motion/layout':
            obj = _obj(data)
            params = obj.get('parameters')
            _require(isinstance(params, dict), 'Stage座標設定が必要です。')
            from engines.motion.core import default_stage_parameters
            defaults = default_stage_parameters()
            _require(set(params) == set(defaults), 'Stage座標設定の項目を確認してください。')
            for key in ('ally_origin', 'enemy_origin', 'basis_x', 'basis_y', 'foot_anchor', 'viewport_size'):
                values = params[key]
                _require(isinstance(values, list) and len(values) == 2 and
                         all(type(v) in (int, float) and abs(v) < 100_000 for v in values),
                         key+'は2つの有限数が必要です。')
            _require(200 <= params['viewport_size'][0] <= 8192 and
                     200 <= params['viewport_size'][1] <= 8192, '画面解像度が範囲外です。')
            _require(0 < params['global_scale'] <= 10, '倍率は0より大きく10以下にしてください。')
            self.motion_project['stage_layout'] = {'status': 'unverified',
               'parameters': copy.deepcopy(params),
               'note': 'プレビュー用の手動調整値。原作実測値ではありません。'}
            return self.motion_project['stage_layout']
        if operation == '/api/motion/inspect':
            obj = _obj(data)
            path = obj.get('path', '')
            source = self._checked('motion', path, must_exist=True)
            _require(source.suffix.lower() == '.exportjson', 'ExportJsonを選択してください。')
            return bridge.inspect_exportjson(source, root / 'assets')
        if operation == '/api/motion/asset':
            obj = _obj(data)
            path = obj.get('path', '')
            source = self._checked('motion', path, must_exist=True)
            _require(source.suffix.lower() in ('.exportjson', '.json'), 'ExportJsonを指定してください。')
            report = bridge.inspect_exportjson(source, root / 'assets')
            self.motion_source = path
            return report
        if operation == '/api/motion/frame':
            _require(self.motion_source is not None, 'プレビュー用ExportJsonを選択してください。')
            source = self._checked('motion', self.motion_source, must_exist=True)
            return bridge.preview_motion(source, root / 'assets', _q(query, 'armature'),
                                         _q(query, 'motion'),
                                         _integer(_q(query, 'frame'), 'frame', 0),
                                         _integer(_q(query, 'width'), 'width', 440),
                                         _integer(_q(query, 'height'), 'height', 340))

        if operation == '/api/audio/preview':
            path = _q(query, 'path')
            if _q(query, 'scene') == '1' and Path(path).suffix.lower() == '.hca':
                path = scene_preview_material_path(root, path)
            source = self._checked('audio', path, must_exist=True)
            from .audio_preview import audio_preview
            return audio_preview(root, path, source, allow_hca=_q(query, 'allow_hca') == '1',
                                 known_sha256=_q(query, 'known_sha256'))

        if operation == '/api/scene/window-defaults':
            from . import scene_logic
            from .scene_render import window_source_size
            entry = _obj(_obj(data).get('entry'))
            return scene_logic.call('window-conversion-defaults', {
                'entry': entry, 'texture': window_source_size(root, entry),
            })

        if operation == '/api/scene/convert-root':
            from . import scene_logic
            obj = _obj(data)
            if obj.get('destination') == 'window':
                from .scene_render import window_source_size
                source = obj.get('source')
                _require(isinstance(source, str) and source.startswith('ui.image.'),
                         '変換元の画像が不正です。')
                entry = _obj(obj['document']['assets']['ui']['image'][source[len('ui.image.'):]])
                obj = {**obj, 'texture': window_source_size(root, entry)}
            return scene_logic.call('convert-root', obj)

        if operation == '/api/scene/insert-root':
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'document', 'reference', 'record'}, '追加の入力項目が不正です。')
            return scene_logic.call('insert-root', obj)
        if operation == '/api/scene/plan-show-image':
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'references', 'previous', 'event_count', 'source'}, '追加表示の入力項目が不正です。')
            return scene_logic.call('plan-show-image', obj)
        if operation == '/api/scene/plan-event-layers':
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'previous', 'draft'}, '追加表示のレイヤー入力項目が不正です。')
            return scene_logic.call('plan-event-layers', [obj['previous'], obj['draft']])
        if operation == '/api/scene/plan-reference-event':
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'roots', 'owner', 'groups', 'events', 'type', 'target'},
                     'イベント追加の入力項目が不正です。')
            return scene_logic.call('plan-reference-event', obj)
        if operation == '/api/scene/edit-root-loading':
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'document', 'reference', 'flag', 'enabled'}, '読み込み設定の入力項目が不正です。')
            return scene_logic.call('edit-root-loading', obj)
        if operation == '/api/scene/edit-audio-registration':
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'document', 'kind', 'name', 'previous', 'file', 'critical', 'prefetch'},
                     '音声登録の入力項目が不正です。')
            return scene_logic.call('edit-audio-registration', obj)
        if operation == '/api/scene/insert-exclusive-toggles':
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'document', 'group', 'prefix', 'count', 'initial', 'position', 'source'},
                     '排他トグル追加の入力項目が不正です。')
            return scene_logic.call('insert-exclusive-toggles', obj)
        if operation == '/api/scene/duplicate-root':
            from . import scene_logic
            return scene_logic.call('duplicate-root', _obj(data))

        if operation == '/api/scene/paste-roots':
            from . import scene_logic
            return scene_logic.call('paste-roots', _obj(data))

        if operation == '/api/scene/reorder-roots':
            from . import scene_logic
            return scene_logic.call('reorder-roots', _obj(data))

        if operation == '/api/scene/bgm-preview':
            from . import scene_logic
            from .audio_preview import audio_preview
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
            result = audio_preview(root, path, self._checked('audio', path, must_exist=True),
                                   allow_hca=obj.get('allow_hca') is True,
                                   known_sha256=playing if isinstance(playing, str) else '')
            if playing:
                retain = scene_logic.call('retain-bgm', {
                    'playing': playing, 'candidate': result['sha256'],
                })
                return {**result, 'retain_bgm': retain}
            return result

        if operation == '/api/quest/item-master-files':
            from .quest_item_master import item_master_files
            return item_master_files(root)
        if operation == '/api/quest/item-master':
            from .quest_item_master import load_item_master
            path = _q(query, 'path')
            return load_item_master(root, path or None)

        if operation == '/api/quest/enemies':
            from .quest_assets import enemy_assets
            return enemy_assets(root)
        if operation == '/api/quest/speed-codes':
            from .quest_assets import speed_codes
            return speed_codes(root)
        if operation == '/api/quest/references':
            obj = _obj(data)
            document = bridge.quest_from_bytes(_json_bytes(obj.get('document')))
            import re
            match = re.search(r'/([0-9]+)\.json$', str(obj.get('path', '')))
            quest_id = int(match.group(1)) if match else 0
            from .quest_assets import quest_references
            return {'findings': quest_references(root, document, quest_id, obj.get('item_master_path'))}
        if operation == '/api/quest/drop-batch':
            from engines.quest.drop_batch import plan_drop_rates, apply_drop_rates
            obj = _obj(data)
            document = obj.get('document')
            _require(isinstance(document, dict), 'Questデータが必要です。')
            normalized = bridge.quest_from_bytes(_json_bytes(document))
            changes, rate, count = plan_drop_rates(
                normalized, obj.get('scope', 'wave'), obj.get('wave', ''),
                str(obj.get('item_id', '')), str(obj.get('percentage', '')),
                obj.get('add_missing', False) is True, str(obj.get('count', '1')))
            maximum = 5000
            _require(len(changes) <= maximum, f'一括編集は最大{maximum}件です。')
            records = [{'wave': c.wave, 'placement': c.placement,
                        'enemy_id': c.enemy_id, 'item_id': c.item_id,
                        'action': c.action, 'old_percent': c.old_percent}
                       for c in changes]
            if obj.get('apply') is True:
                apply_drop_rates(normalized, changes, rate, count)
                raw = bridge.quest_core.serialize_quest(normalized)
                return {'changes': records, 'document': json.loads(raw), 'total': len(records)}
            return {'changes': records, 'total': len(records), 'percentage': str(rate * 100)}

        if operation == '/api/motion/preview':
            source = self._checked('motion', _q(query, 'path'), must_exist=True)
            _require(source.suffix.lower() == '.exportjson', 'ExportJsonを選択してください。')
            return bridge.preview_motion(source, root / 'assets', _q(query, 'armature'),
                                         _q(query, 'motion'), _integer(_q(query, 'frame'), 'frame', 0),
                                         _integer(_q(query, 'width'), 'width', 440),
                                         _integer(_q(query, 'height'), 'height', 340))
        if operation == '/api/quest/sprite':
            source = self._checked('motion', _q(query,'path'), must_exist=True)
            _require(source.suffix.lower() == '.exportjson', 'スプライト用ExportJsonを指定してください。')
            return bridge.preview_motion(source, root/'assets', _q(query,'armature'),
                                         _q(query,'motion'),
                                         _integer(_q(query,'frame'), 'frame', 0), 300, 300)
        if operation == '/api/atlas/open':
            obj = _obj(data)
            path = obj.get('path', '')
            source = self._checked('viewer', path, must_exist=True)
            if source.suffix.lower() == '.exportjson':
                description = bridge.inspect_exportjson(source, root / 'assets')
                return {'kind': 'motion', 'armatures': description['armatures'],
                        'warnings': description['warnings'], 'references': [
                            {'type': item['type'], 'relative_path': item['relative_path']}
                            for item in description['references']]}
            return {**bridge.inspect_atlas(source), 'kind': 'atlas'}
        if operation == '/api/viewer/frame':
            from .viewer_diagnostics import render_pose
            source = self._checked('viewer', _q(query, 'path'), must_exist=True)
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
            from .viewer_diagnostics import inspect_pose
            source = self._checked('viewer', _q(query, 'path'), must_exist=True)
            _require(source.suffix.lower() == '.exportjson', 'ExportJsonを指定してください。')
            return inspect_pose(source, root / 'assets', _q(query, 'armature'),
                                _q(query, 'motion'), _integer(_q(query, 'frame'), 'frame', 0))
        if operation == '/api/viewer/export':
            from .viewer_export import export_sprite, export_motion
            obj = _obj(data)
            kind = obj.get('kind')
            _require(kind in ('sprite', 'motion'), '書き出し形式が不正です。')
            source = self._checked('atlas' if kind == 'sprite' else 'viewer', obj.get('path', ''), must_exist=True)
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
            source = self._checked('atlas', _q(query, 'path'), must_exist=True)
            return bridge.atlas_png(source)
        if operation == '/api/atlas/sprite':
            path, name = _q(query, 'path'), _q(query, 'name')
            source = self._checked('atlas', path, must_exist=True)
            return bridge.sprite_png(source, name)
        if operation == '/api/scene/source-migration':
            from .scene_source_migration import migrate
            obj = _obj(data)
            return migrate(root, choices=obj.get('choices'), expected_plan=obj.get('expected_plan'))
        if operation in ('/api/scene/rename-asset', '/api/scene/rename-references'):
            from . import scene_logic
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
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'entries'}, '削除計画の入力項目が不正です。')
            return scene_logic.call('delete-plan', obj)
        if operation == '/api/scene/delete-assets':
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'document', 'selected', 'initial_choices'}, '削除計画の入力項目が不正です。')
            return scene_logic.call('delete-scene-assets', obj)
        if operation == '/api/scene/configure-toggle-group':
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'toggles', 'members', 'group', 'initial'}, '排他トグル設定の入力項目が不正です。')
            return scene_logic.call('configure-toggle-group', obj)
        if operation == '/api/scene/set-toggle-initial':
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'toggles', 'name', 'default'}, '初期トグル設定の入力項目が不正です。')
            return scene_logic.call('set-toggle-initial', obj)
        if operation == '/api/scene/edit-scroll-group':
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'document', 'previous', 'replacement', 'settings'}, 'スクロール設定の入力項目が不正です。')
            return scene_logic.call('edit-scroll-group', obj)
        if operation == '/api/scene/scroll-event-plan':
            from . import scene_logic
            obj = _obj(data)
            _require(set(obj) == {'previous', 'replacement', 'events'}, 'スクロールイベント更新の入力項目が不正です。')
            return scene_logic.call('scroll-event-plan', obj)
        if operation == '/api/scene/uv':
            from .scene_uv import uv_action
            return uv_action(root, _obj(data))
        if operation == '/api/scene/animation-sheet':
            from .scene_animation_batch import animation_sheet
            obj = _obj(data)
            _require(set(obj) == {'entry', 'start', 'count'}, 'Animationの連続フレーム要求が不正です。')
            return animation_sheet(root, _obj(obj['entry']), obj['start'], obj['count'])
        if operation == '/api/scene/text':
            from .scene_text import text_raster
            obj = _obj(data)
            _require(set(obj) == {'label'}, 'テキストの描画要求が不正です。')
            return text_raster(root, _obj(obj['label']))
        if operation == '/api/scene/image':
            from .scene_render import scene_image
            obj = _obj(data)
            return scene_image(root, obj.get('group'), obj.get('entry'),
                               obj.get('state', 'normal'), obj.get('frame', 0))
        if operation == '/api/scene/animation-info':
            from .scene_render import scene_animation_info
            obj = _obj(data)
            return scene_animation_info(root, _obj(obj.get('entry')))
        if operation == '/api/image':
            from PIL import Image
            path = _q(query, 'path')
            source = self._checked('image', path, must_exist=True)
            with Image.open(io.BytesIO(read_bytes(root, path))) as image:
                _require(image.width * image.height <= 40_000_000, '画像が大きすぎます。')
                resized = image.convert('RGBA')
            resized.thumbnail((1000, 800))
            output = io.BytesIO()
            resized.save(output, 'PNG')
            return output.getvalue()

        if operation == '/api/demo/quest':
            filename = Path(__file__).resolve().parents[1] / 'tests/fixtures/quest/101.json'
            return {'data': bridge.parse_json(filename.read_bytes()),
                    'path': 'out/quest/quest_demo.json', 'sha256': None, 'demo': True}
        if operation == '/api/demo/motion':
            return bridge.motion_summary(self.motion_project)
        raise ValueError('許可されていない操作です。')

    def _close(self) -> None:
        """Release GPU resources before the process exits."""
        self._window = None
        from . import gpu_preview
        gpu_preview.close()
