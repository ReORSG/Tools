from __future__ import annotations

from typing import TYPE_CHECKING
from .. import bridge
from ..drafts import save_draft, load_draft, delete_draft
from ..formation_csv import normalize_studio_csv
from ..storage import MAX_READ, atomic_write, read_bytes, sha256
from .parameters import _obj, _q, _require

if TYPE_CHECKING:
    from ..native_bridge import NativeBridge


def handle(session: NativeBridge, operation: str, query: dict[str, list[str]], data: object) -> object:
    root = session.base_dir
    if operation == '/api/document/open':
        obj = _obj(data)
        tool, path = obj.get('tool'), obj.get('path')
        _require(tool in ('quest', 'scene', 'formation'), '対象ツールが不正です。')
        session._checked(tool, path, must_exist=True)
        source = read_bytes(root, path, MAX_READ)
        if tool == 'formation':
            try:
                decoded = source.decode('utf-8-sig')
            except UnicodeDecodeError as exc:
                raise ValueError('Formation CSVはUTF-8（BOMあり・なし）である必要があります。') from exc
            # Report structural problems at open time with the offending row/column.
            normalize_studio_csv(decoded)
            return {'path': path, 'sha256': sha256(source), 'csv': decoded}
        if tool == 'quest':
            from .. import tools_core
            result = tools_core.call('quest.editor_open', {'content': source.decode('utf-8-sig')})
            parsed, findings = result['document'], result['findings']
        else:
            parsed = bridge.parse_json(source)
            _require(isinstance(parsed, dict) and type(parsed.get('version')) is int and parsed['version'] == 2,
                     'Scene version 2が必要です。')
            from ..scene_documents import scene_references
            parsed = scene_references(root, 'resolve', parsed)
            findings = bridge.validate_scene(parsed)
            from ..scene_uv import document_uv_errors
            findings += [{'severity': 'error', 'message': msg} for msg in document_uv_errors(root, parsed)]
            from ..scene_text import document_text_resource_errors
            findings += [{'severity': 'error', 'message': msg} for msg in document_text_resource_errors(root, parsed)]
        return {'path': path, 'sha256': sha256(source),
                'data': parsed, 'findings': findings,
                'entries': bridge.scene_entries(parsed) if tool == 'scene' else []}

    if operation == '/api/document/validate':
        obj = _obj(data)
        tool, doc = obj.get('tool'), obj.get('data') or {}
        if tool == 'quest':
            _, findings = bridge.quest_serialize(doc)
            if not any(f['severity'] == 'error' for f in findings):
                from ..quest_assets import quest_references
                findings += quest_references(root, doc, 0)
        elif tool == 'scene':
            findings = bridge.validate_scene(doc)
            from ..scene_documents import scene_references, validate_output_fields
            try:
                validate_output_fields(scene_references(root, 'encode', doc))
            except ValueError as error:
                findings.append({'severity': 'error', 'message': str(error)})
            from ..scene_uv import document_uv_errors
            findings += [{'severity': 'error', 'message': msg} for msg in document_uv_errors(root, doc)]
            if not any(f['severity'] == 'error' for f in findings):
                from ..scene_load_diagnostics import resource_findings
                findings += resource_findings(root, doc)
        else:
            raise ValueError('対象ツールが不正です。')
        return {'findings': findings, 'valid': not any(f['severity'] == 'error' for f in findings)}

    if operation == '/api/document/save':
        obj = _obj(data)
        tool, path = obj.get('tool'), obj.get('path')
        session._checked(tool, path, writing=True)
        if tool == 'quest':
            encoded, findings = bridge.quest_serialize(obj.get('data') or {})
            errors = [f for f in findings if f['severity'] == 'error']
            _require(not errors, 'Questの検証に失敗しました。' + (' '+errors[0]['path']+': '+errors[0]['message'] if errors else ''))
            _require(path.lower().endswith('.json'), 'Questの保存先は.jsonが必要です。')
        elif tool == 'scene':
            findings = bridge.validate_scene(obj.get('data') or {})
            from ..scene_uv import document_uv_errors
            findings += [{'severity': 'error', 'message': msg} for msg in document_uv_errors(root, obj.get('data') or {})]
            errors = [f for f in findings if f['severity'] == 'error']
            _require(not errors, 'Sceneの検証に失敗しました。' + (' ' + errors[0]['message'] if errors else ''))
            _require(path.lower().endswith('.json'), 'Sceneの保存先は.jsonが必要です。')
            from ..scene_documents import save_scene_document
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
        session._checked(tool, path, writing=True)
        return {'draft': save_draft(root / 'out', tool, path, obj['data'], obj.get('source_sha256'))}
    if operation == '/api/draft':
        tool, path = _q(query, 'tool'), _q(query, 'path')
        _require(tool in ('quest', 'scene'), '対象ツールが不正です。')
        session._checked(tool, path, writing=True)
        return {'draft': load_draft(root / 'out', tool, path)}
    if operation == '/api/draft/remove':
        obj = _obj(data)
        tool, path = obj.get('tool'), obj.get('path')
        _require(tool in ('quest', 'scene'), '対象ツールが不正です。')
        session._checked(tool, path, writing=True)
        delete_draft(root / 'out', tool, path)
        return {'removed': True}

    raise ValueError('許可されていない操作です。')
