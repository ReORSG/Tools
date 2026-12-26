from __future__ import annotations

from typing import TYPE_CHECKING
from engines.json_encoding import compact_json_bytes as _json_bytes
from .. import bridge, motion_authoring
from ..storage import MAX_READ, atomic_write, read_bytes, sha256
from .parameters import _obj, _q, _require, _integer

if TYPE_CHECKING:
    from ..native_bridge import NativeBridge


def handle(session: NativeBridge, operation: str, query: dict[str, list[str]], data: object) -> object:
    root = session.base_dir
    if operation == '/api/motion':
        summary = bridge.motion_summary(session.motion_project, _q(query, 'key', 'normal_attack'),
                                        _q(query, 'character_id'))
        summary['preview_source'] = session.motion_source
        return summary
    if operation == '/api/motion/edit':
        obj = _obj(data)
        return bridge.update_motion(session.motion_project, obj['key'], obj.get('character_id', ''),
                                    obj['sequence'], obj['markers'])
    if operation == '/api/motion/preset':
        obj = _obj(data)
        session.motion_project = motion_authoring.add_preset(session.motion_project, obj.get('key', ''),
                                                          obj.get('clone_from', 'normal_attack'))
        return bridge.motion_summary(session.motion_project, obj.get('key', ''))
    if operation == '/api/motion/new':
        session.motion_project = bridge.new_motion_project()
        session.motion_source = None
        return bridge.motion_summary(session.motion_project)
    if operation == '/api/motion/load':
        obj = _obj(data)
        path = obj.get('path', '')
        session._checked('project', path, must_exist=True)
        content = read_bytes(root, path, MAX_READ)
        project = bridge.parse_json(content)
        _require(project.get('kind') == 'battle_motion_timing_project'
                 and project.get('schema_version') == 1
                 and 'base_presets' in project,
                 '対応する共通Preset形式のモーションプロジェクトが必要です。')
        project = motion_authoring.edit_project(project, 'ensure_library', {})
        issues = motion_authoring.validate_library(project)
        _require(not issues, 'プロジェクトを検証できません:\n' + '\n'.join(issues[:8]))
        session.motion_project = project
        summary = bridge.motion_summary(project)
        summary.update({'sha256': sha256(content), 'path': path})
        return summary
    if operation == '/api/motion/approve':
        obj = _obj(data)
        _require(obj.get('confirmation') == 'adopt_current_timing', '採用操作の明示確認が必要です。')
        key, cid, note = obj.get('key', ''), obj.get('character_id', ''), obj.get('note', '')
        _require(isinstance(note, str) and len(note) <= 2000,
                 '採用根拠メモを2000文字以内で入力してください。')
        project = motion_authoring.edit_project(session.motion_project, 'approve_library',
                                               {'key': key, 'character_id': cid, 'note': note})
        session.motion_project = project
        return bridge.motion_summary(project, key, cid)
    if operation == '/api/motion/save':
        obj = _obj(data)
        project = motion_authoring.edit_project(session.motion_project, 'storage', {})
        issues = motion_authoring.validate_library(project)
        _require(not issues, '保存前の検証に失敗しました:\n' + '\n'.join(issues[:8]))
        path = obj.get('path', 'out/battle_motion_project.bmtproj.json')
        _require(path.endswith('.bmtproj.json'), '保存先は.bmtproj.jsonとしてください。')
        session._checked('motion', path, writing=True)
        return atomic_write(root, path, _json_bytes(project), expected_hash=obj.get('expected_sha256'),
                            overwrite=bool(obj.get('overwrite', False)))
    if operation == '/api/motion/export':
        obj = _obj(data)
        export = motion_authoring.export_library(session.motion_project)
        path = obj.get('path', 'out/battle_motion_timing.json')
        _require(path.endswith('.json'), 'JSONとして保存してください。')
        session._checked('motion', path, writing=True)
        return atomic_write(root, path, _json_bytes(export), expected_hash=obj.get('expected_sha256'),
                            overwrite=bool(obj.get('overwrite', False)))
    if operation == '/api/motion/layout':
        obj = _obj(data)
        from .. import tools_core
        session.motion_project['stage_layout'] = tools_core.call('motion.preview_layout', {'parameters': obj.get('parameters')})
        return session.motion_project['stage_layout']
    if operation == '/api/motion/inspect':
        obj = _obj(data)
        path = obj.get('path', '')
        source = session._checked('motion', path, must_exist=True)
        _require(source.suffix.lower() == '.exportjson', 'ExportJsonを選択してください。')
        return bridge.inspect_exportjson(source, root / 'assets')
    if operation == '/api/motion/asset':
        obj = _obj(data)
        path = obj.get('path', '')
        source = session._checked('motion', path, must_exist=True)
        _require(source.suffix.lower() in ('.exportjson', '.json'), 'ExportJsonを指定してください。')
        report = bridge.inspect_exportjson(source, root / 'assets')
        session.motion_source = path
        return report
    if operation == '/api/motion/frame':
        _require(session.motion_source is not None, 'プレビュー用ExportJsonを選択してください。')
        source = session._checked('motion', session.motion_source, must_exist=True)
        return bridge.preview_motion(source, root / 'assets', _q(query, 'armature'),
                                     _q(query, 'motion'),
                                     _integer(_q(query, 'frame'), 'frame', 0),
                                     _integer(_q(query, 'width'), 'width', 440),
                                     _integer(_q(query, 'height'), 'height', 340))

    if operation == '/api/motion/preview':
        source = session._checked('motion', _q(query, 'path'), must_exist=True)
        _require(source.suffix.lower() == '.exportjson', 'ExportJsonを選択してください。')
        return bridge.preview_motion(source, root / 'assets', _q(query, 'armature'),
                                     _q(query, 'motion'), _integer(_q(query, 'frame'), 'frame', 0),
                                     _integer(_q(query, 'width'), 'width', 440),
                                     _integer(_q(query, 'height'), 'height', 340))
    raise ValueError('許可されていない操作です。')
