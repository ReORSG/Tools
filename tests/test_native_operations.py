"""Integration tests for direct WebView calls with no HTTP compatibility stack."""
from __future__ import annotations

import copy
import json
from pathlib import Path

import pytest

from server.native_bridge import NativeBridge
from server.storage import StorageError, safe_relative, atomic_write, sha256

ROOT = Path(__file__).resolve().parents[1]


@pytest.fixture
def native(tmp_path):
    client = NativeBridge(tmp_path)
    yield client, tmp_path
    client._close()


def call(native, action, payload=None):
    return native[0].request(action, payload)


@pytest.mark.integration
def test_required_directories_exist_and_health_reports_usable_paths(native):
    _, root = native
    assert call(native, '/api/health')['data']['paths']['quest'] == './out/quest/'
    assert (root / 'assets').is_dir() and (root / 'out/scene').is_dir()
    assert (root / 'out/dict').is_dir()
    assert not (root / 'out/assets').exists()
    assert call(native, '/api/health')['data']['paths']['scene'] == './out/scene/'
    from engines.quest.quest_core import quest_output_path
    assert quest_output_path(root / 'out', 101) == root / 'out/quest/101.json'
    for removed in ('/api/compat/launch','/api/scene/resolution-migration','/api/skill-quest-logic/open','/api/skill-quest-logic/save'):
        assert not native[0].request(removed, {})['ok']
    assert not (root / 'out/assets').exists()


@pytest.mark.integration
def test_path_safety_and_symlink_guard(native):
    _, root = native
    (root / 'assets/input.json').write_text('{}')
    git_dir = root / 'out/.git'
    git_dir.mkdir()
    metadata = git_dir / 'config'
    metadata.write_bytes(b'repository configuration')
    for path in ('../outside.json', '/etc/passwd', 'C:/foo', 'a/../../bad', '', 'out/.git/config', 'out/.GIT/test.json'):
        with pytest.raises(StorageError):
            safe_relative(root, path)
    (root / 'assets/linked.json').symlink_to(root / 'assets/input.json')
    with pytest.raises(StorageError):
        safe_relative(root, 'assets/linked.json')
    assert not call(native, '/api/document/open', {'tool': 'quest', 'path': '../outside.json'})['ok']
    assert metadata.read_bytes() == b'repository configuration'
    from server.paths import checked_path
    for path in ('out/assets/motion.json', 'out/.git/motion.json'):
        with pytest.raises(StorageError):
            checked_path(root, 'motion', path, writing=True)
    assert not (root / 'out/assets').exists()


@pytest.mark.integration
def test_write_and_backup_conflict(native):
    _, root = native
    result = atomic_write(root, 'out/test.json', b'one')
    with pytest.raises(StorageError):
        atomic_write(root, 'out/test.json', b'two')
    with pytest.raises(StorageError):
        atomic_write(root, 'out/test.json', b'two', overwrite=True, expected_hash='bad')
    next_result = atomic_write(root, 'out/test.json', b'two', overwrite=True,
                               expected_hash=result['sha256'])
    assert next_result['backup'] is None
    assert (root / 'out/test.json').read_bytes() == b'two'


@pytest.mark.integration
def test_quest_open_validate_save_and_backup(native):
    _, root = native
    filename = 'out/quest/101.json'
    (root / filename).write_bytes((ROOT / 'tests/fixtures/quest/101.json').read_bytes())
    opened = call(native, '/api/document/open', {'tool': 'quest', 'path': filename})
    assert opened['ok'], opened
    doc = opened['data']['data']
    checked = call(native, '/api/document/validate', {'tool': 'quest', 'path': filename, 'data': doc})
    assert checked['data']['valid']
    doc['wave1']['placement']['slots']['1']['id'] = 9010
    doc['enemy_status']['9010'] = {'objecttype':0,'animationeffect':0,'attribute':0,'hp':120,'attack':20,'defense':10,'speed':4,'skill1':1,'skill2':2,'gold':5}
    saved = call(native, '/api/document/save', {
        'tool': 'quest', 'path': filename, 'data': doc,
        'overwrite': True, 'expected_sha256': opened['data']['sha256'],
    })
    assert saved['ok'] and saved['data']['backup'] is None
    assert json.loads((root / filename).read_text())['wave1']['placement']['slots']['1']['id'] == 9010
    raw_json = (root / filename).read_bytes()
    assert raw_json == json.dumps(json.loads(raw_json), ensure_ascii=False, separators=(',', ':')).encode('utf-8')
    assert not call(native, '/api/document/save', {
        'tool': 'quest', 'path': filename, 'data': doc,
        'overwrite': True, 'expected_sha256': opened['data']['sha256'],
    })['ok']
    broken = copy.deepcopy(doc)
    broken['wave1']['placement']['slots']['1']['id'] = -1
    assert not call(native, '/api/document/save', {
        'tool': 'quest', 'path': 'out/quest/invalid.json', 'data': broken,
    })['ok']
    assert not (root / 'out/quest/invalid.json').exists()


@pytest.mark.integration
def test_scene_save_and_validate(native):
    _, root = native
    scene = {'version': 2, 'scene': 'demo', 'assets': {'ui': {'image': {
        'overlay': {'file': './assets/a.png', 'px': 10, 'py': -20, 'sx': 1, 'sy': 1, 'rotate': 0}},
        'button': {}}, 'animation': {}}}
    location = 'out/scene/demo.json'
    result = call(native, '/api/document/save', {'tool': 'scene', 'path': location, 'data': scene})
    assert result['ok'], result
    assert (root/location).read_bytes() == json.dumps(scene, ensure_ascii=False, separators=(',', ':')).encode('utf-8')
    assert call(native, '/api/document/open', {'tool': 'scene', 'path': location})['data']['entries'][0]['x'] == 10
    wrong = copy.deepcopy(scene)
    wrong['version'] = 99
    assert not call(native, '/api/document/save', {
        'tool': 'scene', 'path': 'out/scene/invalid.json', 'data': wrong,
    })['ok']


@pytest.mark.integration
def test_formation_csv_and_validation(native):
    _, root = native
    csv_text = ('ID,Name,Description,GridID1,Effect,GridID2,Effect,GridID3,Effect,GridID4,Effect,GridID5,Effect\n'
                '1,Example,,1,NONE,3,BATTLE_ALL_ATKUP5,4,NONE,5,NONE,6,NONE\n')
    result = call(native, '/api/document/save', {
        'tool': 'formation', 'path': 'out/assets/data/formation/formation.csv', 'csv': csv_text,
    })
    assert result['ok'], result
    assert (root / 'out/assets/data/formation/formation.csv').read_bytes().startswith(b'\xef\xbb\xbf')
    opened = call(native, '/api/document/open', {
        'tool': 'formation', 'path': 'out/assets/data/formation/formation.csv',
    })
    assert opened['ok'] and 'ATKUP5' in opened['data']['csv']
    assert not call(native, '/api/document/save', {
        'tool': 'formation', 'path': 'assets/formation/invalid.csv',
        'csv': csv_text.replace('BATTLE_ALL_ATKUP5', 'BATTLE_ALL_NONE'),
    })['ok']


@pytest.mark.integration
def test_motion_base_and_character_override(native):
    _, root = native
    original = call(native, '/api/motion')['data']
    motion = original['sequence']
    motion['wait_after_ticks'][0] = 8
    updated = call(native, '/api/motion/edit', {
        'key': 'normal_attack', 'character_id': '', 'sequence': motion, 'markers': [],
    })
    assert updated['ok'] and updated['data']['sequence']['wait_after_ticks'][0] == 8
    special = call(native, '/api/motion?character_id=1500')['data']['sequence']
    special['wait_after_ticks'][0] = 16
    changed = call(native, '/api/motion/edit', {
        'key': 'normal_attack', 'character_id': '1500', 'sequence': special, 'markers': [],
    })
    assert changed['ok'] and changed['data']['sequence']['wait_after_ticks'][0] == 16
    assert call(native, '/api/motion')['data']['sequence']['wait_after_ticks'][0] == 8
    assert call(native, '/api/motion/save', {'path': 'out/project.bmtproj.json'})['ok']
    document = json.loads((root / 'out/project.bmtproj.json').read_text())
    raw_json = (root / 'out/project.bmtproj.json').read_bytes()
    assert raw_json == json.dumps(json.loads(raw_json), ensure_ascii=False, separators=(',', ':')).encode('utf-8')
    assert '1500' in document['character_overrides'] and not document['sequences']
    assert '1500' in call(native, '/api/motion/load', {
        'path': 'out/project.bmtproj.json',
    })['data']['character_ids']


@pytest.mark.integration
@pytest.mark.compatibility
def test_old_actor_motion_project_is_explicitly_rejected(native):
    _, root = native
    path = 'out/old.bmtproj.json'
    (root / path).write_text(json.dumps({
        'kind': 'battle_motion_timing_project', 'schema_version': 1,
        'sequences': [], 'markers': [],
    }))
    result = call(native, '/api/motion/load', {'path': path, 'migrate': True})
    assert not result['ok']
    assert '共通Preset形式' in result['detail']


@pytest.mark.integration
def test_motion_requires_explicit_approval_before_export(native):
    _, root = native
    path = 'out/battle_motion_timing.json'
    assert not call(native, '/api/motion/export', {'path': path})['ok']
    assert not call(native, '/api/motion/approve', {
        'key': 'normal_attack', 'confirmation': 'auto',
    })['ok']
    for preset in ('normal_attack', 'special_attack'):
        assert call(native, '/api/motion/approve', {
            'key': preset, 'confirmation': 'adopt_current_timing',
            'note': '合成素材の調整値を採用',
        })['ok']
    exported = call(native, '/api/motion/export', {'path': path})
    assert exported['ok'], exported
    result = json.loads((root / path).read_text())
    raw_json = (root / path).read_bytes()
    assert raw_json == json.dumps(json.loads(raw_json), ensure_ascii=False, separators=(',', ':')).encode('utf-8')
    assert result['kind'] == 'battle_motion_timing_preset_export'
    assert 'actors' not in result and 'sequences' not in result


@pytest.mark.integration
def test_draft_is_separate_from_source(native):
    _, root = native
    path = 'out/quest/original.json'
    (root / path).write_text('{"wave1":{"placement":{"mode":"fixed","slots":{}}}}')
    before = (root / path).read_bytes()
    draft = {'wave1': {'placement': {'mode': 'fixed', 'slots': {
        '1': {'bosstype':0,'id': 9001, 'multi': [], 'drop': {}}
    }}}}
    saved = call(native, '/api/draft/save', {
        'tool': 'quest', 'path': path, 'data': draft, 'source_sha256': sha256(before),
    })
    assert saved['ok']
    assert (root / path).read_bytes() == before
    recovered = call(native, '/api/draft?tool=quest&path=' + path)
    assert recovered['data']['draft']['data'] == draft
    raw = (root / 'out' / saved['data']['draft']).read_bytes()
    assert raw == json.dumps(json.loads(raw), ensure_ascii=False, separators=(',', ':')).encode('utf-8')
    assert call(native, '/api/draft/remove', {'tool': 'quest', 'path': path})['ok']
    assert call(native, '/api/draft?tool=quest&path=' + path)['data']['draft'] is None


@pytest.mark.integration
def test_file_picker_is_limited_to_per_tool_directories(native):
    _, root = native
    for name in ('out/quest/quest.json', 'out/scene/scene.json', 'assets/input.json'):
        (root / name).write_text('{}')
    assert [item['path'] for item in call(native, '/api/files?kind=quest')['data']['files']] == [
        'out/quest/quest.json',
    ]
    assert [item['path'] for item in call(native, '/api/files?kind=scene')['data']['files']] == [
        'out/scene/scene.json',
    ]
    for path in ('assets/input.json', 'out/scene/scene.json', 'out/quest.json'):
        assert not call(native, '/api/document/open', {'tool': 'quest', 'path': path})['ok']
    for path in ('out/quest/quest.json', 'assets/input.json'):
        assert not call(native, '/api/document/open', {'tool': 'scene', 'path': path})['ok']


@pytest.mark.integration
def test_fixed_output_scope(native):
    _, root = native
    quest = {'wave1': {'placement': {'mode': 'fixed', 'slots': {}}}}
    scene = {'version': 2, 'scene': 'test', 'assets': {'ui': {'image': {}, 'button': {}}}}
    for path in ('assets/test.json', 'out/test.json', 'out/scene/test.json', 'out/assets/quest/test.json'):
        assert not call(native, '/api/document/save', {'tool': 'quest', 'path': path, 'data': quest})['ok']
    for path in ('assets/test.json', 'out/test.json', 'out/quest/test.json', 'out/assets/scene/test.json'):
        assert not call(native, '/api/document/save', {'tool': 'scene', 'path': path, 'data': scene})['ok']
    assert not call(native, '/api/motion/save', {
        'path': 'assets/invalid.bmtproj.json',
    })['ok']
    assert not (root / 'assets/test.json').exists()
    assert not (root / 'out/assets').exists()


@pytest.mark.integration
def test_refuse_symlinked_fixed_directory(tmp_path):
    from server.native_bridge import NativeBridge
    (tmp_path / 'assets').mkdir()
    (tmp_path / 'out').mkdir()
    outside = tmp_path.parent / (tmp_path.name + '_elsewhere')
    outside.mkdir(exist_ok=True)
    try:
        (tmp_path / 'out/scene').symlink_to(outside, target_is_directory=True)
    except (NotImplementedError, OSError):
        pytest.skip('シンボリックリンクを利用できません。')
    with pytest.raises(StorageError):
        NativeBridge(tmp_path)
