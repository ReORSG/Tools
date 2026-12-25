"""Behavior-level contracts for previously under-tested data and filesystem failures.

Assertions use serialized results and actual files, not source text or CSS values.
All fixtures are synthetic; this is not a Windows WebView2 certification.
"""
from __future__ import annotations

import copy
import csv
import io
import json
from pathlib import Path

import pytest

from engines.quest import quest_core
from server import scene_documents, storage
from server.native_bridge import NativeBridge
from server.storage import StorageError


QUEST_FIXTURE = Path(__file__).parent / 'fixtures' / 'quest' / '101.json'


@pytest.mark.unit
@pytest.mark.compatibility
def test_every_character_speed_survives_quest_json_roundtrip():
    """All 33 levels, not just the fastest and slowest, are valid persisted values."""
    original = json.loads(QUEST_FIXTURE.read_text(encoding='utf-8'))
    for level in range(33):
        document = copy.deepcopy(original)
        document['enemy_status']['9001']['speed'] = level
        encoded = quest_core.serialize_quest(document)
        reopened = quest_core.parse_json_bytes(encoded)
        assert reopened['enemy_status']['9001']['speed'] == level, level
        assert type(reopened['enemy_status']['9001']['speed']) is int, level
        assert quest_core.serialize_quest(reopened) == encoded, level


@pytest.mark.unit
@pytest.mark.parametrize('speed', [-1, 33, 0.5, True, None, 'SS9'])
def test_invalid_speed_never_serializes_as_a_valid_quest(speed):
    document = json.loads(QUEST_FIXTURE.read_text(encoding='utf-8'))
    document['enemy_status']['9001']['speed'] = speed
    errors = {finding.code for finding in quest_core.validate_quest(document)
              if finding.severity == 'error'}
    expected_code = 'QUEST_STATUS_MISSING_FIELD' if speed is None else 'QUEST_SPEED_VALUE'
    assert expected_code in errors
    with pytest.raises(quest_core.QuestError):
        quest_core.serialize_quest(document)


@pytest.mark.integration
def test_atomic_write_failure_keeps_original_bytes_and_removes_temp(tmp_path, monkeypatch):
    """A failed filesystem replacement must not partially replace the source."""
    original = b'previous valid document\n'
    first = storage.atomic_write(tmp_path, 'out/scene/old.json', original)
    target = tmp_path / 'out/scene/old.json'

    def fail_replace(source: str, destination: str) -> None:
        raise OSError('injected filesystem replacement error')

    with monkeypatch.context() as patch:
        patch.setattr(storage.os, 'replace', fail_replace)
        with pytest.raises(OSError, match='injected filesystem'):
            storage.atomic_write(tmp_path, 'out/scene/old.json',
                                 b'partial update', overwrite=True,
                                 expected_hash=first['sha256'])
    assert target.read_bytes() == original
    assert not list(target.parent.glob('.old.json.*.tmp'))
    backups = list(target.parent.glob('old.json.*.bak'))
    assert not backups


@pytest.mark.integration
def test_failed_scene_rename_does_not_lose_original_scene(tmp_path, monkeypatch):
    """The original document must remain valid if saving under a new name fails."""
    native = NativeBridge(tmp_path)
    try:
        original = {'version': 2, 'scene': 'original',
                    'assets': {'ui': {'image': {}, 'button': {}, 'toggle button': {}, 'window': {}},
                               'animation': {}, 'background': {}, 'se': {}, 'bgm': {}},
                    'asset_order': []}
        old_relative = 'out/scene/original.json'
        created = native.request('/api/document/save', {
            'tool': 'scene', 'path': old_relative, 'data': original,
        })
        assert created['ok'], created
        source = tmp_path / old_relative
        initial = source.read_bytes()

        def fail_save(*args, **kwargs):
            raise StorageError('injected destination write failure')

        renamed = copy.deepcopy(original)
        renamed['scene'] = 'renamed'
        with monkeypatch.context() as patch:
            patch.setattr(scene_documents, 'atomic_write', fail_save)
            result = native.request('/api/document/save', {
                'tool': 'scene', 'path': old_relative, 'data': renamed,
                'expected_sha256': created['data']['sha256'], 'overwrite': True,
            })
        assert result['ok'] is False
        assert source.read_bytes() == initial
        assert not (tmp_path / 'out/scene/renamed.json').exists()
        reopened = native.request('/api/document/open', {'tool': 'scene', 'path': old_relative})
        assert reopened['ok'] and reopened['data']['data']['scene'] == 'original'
    finally:
        native._close()


@pytest.mark.integration
@pytest.mark.parametrize('route', ['/api/scene/folder?kind=image', '/api/viewer/folder'])
def test_material_folder_navigation_is_scoped_and_hides_symlink_entries(tmp_path, route):
    image_root = tmp_path / 'assets/image'
    (image_root / 'visible').mkdir(parents=True)
    (image_root / '.private').mkdir()
    (image_root / 'visible' / 'image.png').write_bytes(b'png contents are not decoded during listing')
    (image_root / 'visible' / 'animation.plist').write_text('<plist/>', encoding='utf-8')
    try:
        (image_root / 'shortcut').symlink_to(image_root / 'visible', target_is_directory=True)
    except (OSError, NotImplementedError):
        pass
    native = NativeBridge(tmp_path)
    try:
        listing = native.request(f'{route}&directory=assets%2Fimage' if '?' in route
                                 else f'{route}?directory=assets%2Fimage')
        assert listing['ok'], listing
        assert [item['name'] for item in listing['data']['directories']] == ['visible']
        for invalid in ('assets%2Fimage%2F..', '%2Ftmp', 'assets%2Fimage%2Fshortcut',
                        'assets%2Fimage%2Fmissing', 'assets%2F%2E%2E%2Fout'):
            path = f'{route}&directory={invalid}' if '?' in route else f'{route}?directory={invalid}'
            assert not native.request(path)['ok'], (route, invalid)
        child = native.request((f'{route}&directory=assets%2Fimage%2Fvisible'
                                if '?' in route else f'{route}?directory=assets%2Fimage%2Fvisible'))
        assert child['ok'], child
        expected = 'image.png' if 'scene' in route else 'animation.plist'
        assert [item['name'] for item in child['data']['files']] == [expected]
    finally:
        native._close()


@pytest.mark.integration
@pytest.mark.compatibility
def test_public_export_and_metadata_preserve_editing_sources(tmp_path):
    from server import character_master, extra_masters, formation_csv, public_data
    from server.master_paths import default_master_path
    from zipfile import ZipFile
    def put(path, data):
        target = tmp_path/path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        return target
    rows = {
        'skill': [['1',' 技,名 ', '引用符「\"」\n改行\r単独CR\r\nCRLF', 'ENEMY_ONE_ATTACK','','1','0','0'],
                  ['2','','','ENEMY_ONE_ATTACK','','1','0','0']],
        'ability': [['1','能力名','攻撃と無関係の表示文,\n\"文字列\"','SELF_BUFF_ATK','ALWAYS','1',''],
                    ['2','','','SELF_BUFF_ATK','ALWAYS','1','']],
        'tactics': [['1','作戦名','説明\n<表示専用>','100','PARTY_ALL','','0','BUFF_ATK','1','0'],
                    ['2','','','100','PARTY_ALL','','0','BUFF_ATK','1','0']],
        'offline_item': [[str(i),name,'item.png'] for i,name in extra_masters.OFFLINE_ITEM_NAMES.items()],
    }
    for kind, data in rows.items():
        put(default_master_path(kind), extra_masters.csv_bytes(kind, data))
    put(default_master_path('character'), character_master.csv_bytes([[1001,0,1,100,10,10,1,1,0,1,0,0,0,0]]))
    formation_rows = [
        ['1', "'=陣形", '引用符\"と,改行\r\n本文', '1','BATTLE_ALL_SKILLPOWERDOWN1', *([''] * 8)],
        ['2', '陣形' * 10, '', '1','NONE', *([''] * 8)],
        ['3', '+名称', '説明' * 128, '1','NONE', *([''] * 8)],
    ]
    def formation_bytes(data):
        buffer = io.StringIO(newline='')
        writer = csv.writer(buffer, lineterminator='\r\n')
        writer.writerow(formation_csv.HEADERS)
        writer.writerows(data)
        return buffer.getvalue().encode('utf-8-sig')
    formation = put('out/assets/data/formation/formation.csv', formation_bytes(formation_rows))
    # Studio still prefixes formula-like cells; publishing must not add/remove it.
    studio_rows = list(csv.reader(io.StringIO(formation_csv.normalize_formation_csv(formation_bytes(formation_rows).decode('utf-8-sig')).decode('utf-8-sig'), newline='')))
    assert studio_rows[1][1] == formation_rows[0][1]
    assert studio_rows[3][1] == "'" + formation_rows[2][1]
    # No calculation sidecar is required by the current Skill CSV contract.
    assert 'data/skill/skill_quest_logic.json' not in public_data.collect(tmp_path)
    logic = put('out/assets/data/skill/skill_quest_logic.json', b'obsolete original')
    assert 'data/skill/skill_quest_logic.json' not in public_data.collect(tmp_path)
    original = {p:p.read_bytes() for p in tmp_path.rglob('*.csv')}
    original[logic] = logic.read_bytes()
    # Optional display records accept integer zero, not null.
    for kind, group, ident, fields in (
        ('character', 'characters', '1001', {'animationeffect': -2147483648}),
        ('skill', 'skills', '1', {'voice': 0, 'skillcost': 2147483647}),
    ):
        relative = f'data/{kind}/{kind}_quest_display.json'
        display = put('out/'+relative, json.dumps({'schema_version':1, group:{ident:fields}}).encode())
        valid = display.read_bytes()
        assert public_data.collect(tmp_path)[relative] == valid
        for field in fields:
            for bad in (None, True, '0', 0.0, 2147483648, -2147483649):
                display.write_text(json.dumps({'schema_version':1, group:{ident:{**fields, field:bad}}}))
                with pytest.raises(ValueError, match='整数'):
                    public_data.collect(tmp_path)
        display.unlink()
    doc = {'clear_rewards': [], 'enemy_status': {'5': {'objecttype':0,'animationeffect':0,'attribute':0,'hp':10,'attack':1,'defense':1,'speed':0,'skill1':1,'skill2':0,'gold':0}},'wave1':{'placement':{'mode':'fixed','slots':{'1':{'bosstype':0,'id':5,'multi':[],'drop':{'1':{'probability':1,'count':1}}}}}}}
    path = 'out/quest/7.json'
    quest = put(path, quest_core.serialize_quest(doc))
    bridge = NativeBridge(tmp_path)
    try:
        for bad in (None, 3, True, '0'):
            invalid = copy.deepcopy(doc)
            invalid['enemy_status']['5']['objecttype'] = bad
            with pytest.raises(quest_core.QuestError):
                quest_core.serialize_quest(invalid)
        assert not bridge.request('/api/quest/metadata/open', {'path':path})['ok']
        # Initial clear rewards are mandatory and preserve duplicate rows/order.
        obsolete = put('out/data/rewards.json', b'{"quest_rewards":{}}')
        invalid = copy.deepcopy(doc)
        del invalid['clear_rewards']
        quest.write_text(json.dumps(invalid), encoding='utf-8')
        with pytest.raises(quest_core.QuestError):
            public_data.collect(tmp_path, include_quests=True)
        for bad in (None, {}, [{'item_id':1,'count':0}], [{'item_id':1,'count':quest_core.MAX_AMOUNT+1}],
                    [{'item_id':True,'count':1}], [{'item_id':1,'count':'1'}], [{'item_id':1,'count':1,'extra':0}]):
            with pytest.raises(quest_core.QuestError):
                quest_core.serialize_quest(dict(doc, clear_rewards=bad))
        quest.write_bytes(quest_core.serialize_quest(dict(doc,clear_rewards=[{'item_id':99,'count':1}])))
        with pytest.raises(ValueError, match='Offline Item ID'):
            public_data.collect(tmp_path, include_quests=True)
        invalid = dict(doc,clear_rewards=[{'item_id':1,'count':quest_core.MAX_AMOUNT-4},{'item_id':1,'count':1}])
        with pytest.raises(quest_core.QuestError, match='報酬上界'):
            quest_core.serialize_quest(invalid)
        doc['clear_rewards'] = [{'item_id':1,'count':2},{'item_id':2,'count':3},{'item_id':1,'count':4}]
        quest.write_bytes(quest_core.serialize_quest(doc))
        out = bridge.request('/api/public-data/export', {'filename':'test.zip','include_quests':True,'include_gacha':False})
        assert out['ok'], out
        with ZipFile(tmp_path/out['data']['path']) as archive:
            assert set(archive.namelist()) == {p.relative_to(tmp_path/'out').as_posix() for p in original if p != logic} | {'quest/7.json','game_assets_manifest.json'}
            assert 'data/skill/skill_quest_logic.json' not in archive.namelist()
            manifest = json.loads(archive.read('game_assets_manifest.json'))
            assert manifest['schema_version'] == 1
            assert [e['path'] for e in manifest['files']] == sorted('./assets/' + name for name in archive.namelist() if name != 'game_assets_manifest.json')
            for entry in manifest['files']:
                data = archive.read(entry['path'].removeprefix('./assets/'))
                assert entry['size_bytes'] == len(data) and entry['sha256'] == storage.sha256(data)
            assert {e['kind'] for e in manifest['files']} == {'character_csv','skill_csv','ability_csv','tactics_csv','offline_item_csv','formation_csv','quest_json'}
            for kind, expected in rows.items():
                raw = archive.read(default_master_path(kind).removeprefix('out/'))
                assert not raw.startswith(b'\xef\xbb\xbf')
                assert extra_masters.parse_csv(kind, raw) == expected
            raw = archive.read('data/formation/formation.csv')
            assert raw.startswith(b'\xef\xbb\xbf') and raw.endswith(b'\r\n')
            assert list(csv.reader(io.StringIO(raw.decode('utf-8-sig'), newline=''))) == [formation_csv.HEADERS, *formation_rows]
            assert character_master.parse_csv(archive.read(default_master_path('character').removeprefix('out/'))) == [[1001,0,1,100,10,10,1,1,0,1,0,0,0,0]]
        # Public-only conversion, including unused status rows; preserve exact authoring bytes.
        editing = copy.deepcopy(doc)
        editing['enemy_status']['5']['skill1'] = '1'
        editing['enemy_status']['5']['skill2'] = '2'
        editing['enemy_status']['6'] = dict(editing['enemy_status']['5'], skill1='0', skill2='2')
        editing['enemy_status']['7'] = dict(editing['enemy_status']['5'], skill1='0', skill2='0')
        editing_raw = quest_core.serialize_quest(editing)
        quest.write_bytes(editing_raw)
        from server.quest_assets import quest_references
        assert not [f for f in quest_references(tmp_path, editing, 7) if f['code'].startswith('SKILL_') and f['severity'] == 'reference_error']
        for bad in ('01',' 1','1 ','+1','-1','1.0','1e0','１','技,名','4294967295',4294967295,'99',99,True,None,1.5):
            broken = copy.deepcopy(editing)
            broken['enemy_status']['6']['skill1'] = bad
            quest.write_text(json.dumps(broken, ensure_ascii=False), encoding='utf-8')
            with pytest.raises(ValueError, match=r'Quest 7/EnemyID 6/skill1'):
                public_data.collect(tmp_path, include_quests=True)
        broken = copy.deepcopy(editing)
        broken['enemy_status']['6']['skill1'] = 2
        quest.write_text(json.dumps(broken), encoding='utf-8')
        with pytest.raises(ValueError, match='重複'):
            public_data.collect(tmp_path, include_quests=True)
        quest.write_bytes(editing_raw)
        for field, row_path in (('animationeffect', ('enemy_status','6')), ('bosstype', ('wave1','placement','slots','1'))):
            invalid = copy.deepcopy(editing)
            row = invalid
            for key in row_path:
                row = row[key]
            row[field] = None
            quest.write_text(json.dumps(invalid), encoding='utf-8')
            with pytest.raises(quest_core.QuestError):
                public_data.collect(tmp_path, include_quests=True)
        quest.write_bytes(editing_raw)
        # Distinct Quest files own their rewards; obsolete reward files are ignored.
        # Existing byte-preserved originals are not silently reformatted by public export.
        quest8 = put('out/quest/8.json', json.dumps(dict(doc,clear_rewards=[]), indent=2).encode('utf-8') + b'\n')
        put('assets/image/fixture.PNG', b'fixture dictionary data')
        bundle = public_data.collect(tmp_path, include_quests=True, include_dictionaries=True)
        assert quest.read_bytes() == editing_raw
        published = quest_core.parse_json_bytes(bundle['quest/7.json'])
        assert [(row['skill1'],row['skill2']) for row in published['enemy_status'].values()] == [(1,2),(0,2),(0,0)]
        assert all(type(row[field]) is int for row in published['enemy_status'].values() for field in ('skill1','skill2'))
        assert published['wave1'] == editing['wave1']
        assert bundle['quest/8.json'] == quest8.read_bytes()
        assert published['clear_rewards'] == editing['clear_rewards']
        assert 'data/rewards.json' not in bundle
        assert obsolete.read_bytes() == b'{"quest_rewards":{}}'
        entries = {e['path']:e for e in json.loads(bundle['game_assets_manifest.json'])['files']}
        for name in ('quest/7.json','quest/8.json'):
            assert entries['./assets/'+name]['sha256'] == storage.sha256(bundle[name])
        assert entries['./assets/quest/7.json']['sha256'] != storage.sha256(editing_raw)
        assert {path for path,e in entries.items() if e['kind']=='asset_dictionary'} == {'./assets/dict/'+f'{ext}/assets_dict.json' for ext in ('css','exportjson','hca','html','jpg','js','json','otf','plist','png','ttc','ttf','usm')}
        for path,e in entries.items():
            raw=bundle[path.removeprefix('./assets/')]
            assert e['size_bytes']==len(raw) and e['sha256']==storage.sha256(raw)
        # Route mapping is a separate manifest kind, not one of the ten user dictionaries.
        from server import quest_routes
        scene_file = put(quest_routes.SCENE_PATH, b'{"version":2,"scene":"quest/quest_select","assets":{"ui":{"button":{"button_a":{},"button_b":{}}}}}')
        route_file = put(quest_routes.ROUTE_PATH, b'{"button_a":7,"button_b":7}')
        routed = public_data.collect(tmp_path, include_quests=True, include_dictionaries=True)
        route_name = 'data/quest/quest_routes.json'
        assert routed[route_name] == route_file.read_bytes()
        route_entry = next(e for e in json.loads(routed['game_assets_manifest.json'])['files'] if e['kind']=='quest_routes_json')
        assert route_entry == {'path':'./assets/'+route_name,'kind':'quest_routes_json','size_bytes':len(routed[route_name]),'sha256':storage.sha256(routed[route_name])}
        assert routed['asset_dictionary_sha256.json'] == bundle['asset_dictionary_sha256.json']
        assert route_name not in public_data.collect(tmp_path)
        assert 'scene/quest/quest_select.json' not in routed
        route_file.write_bytes(b'{"button_a":999}')
        with pytest.raises(ValueError, match='Quest 999'):
            public_data.collect(tmp_path, include_quests=True)
        route_file.write_bytes(b'{"missing":7}')
        with pytest.raises(ValueError, match='同名ボタン'):
            public_data.collect(tmp_path, include_quests=True)
        route_file.unlink(); scene_file.unlink()
        hashes = json.loads(bundle['asset_dictionary_sha256.json'])['files']
        assert {e['path'] for e in hashes} == {f'{ext}/assets_dict.json' for ext in ('css','exportjson','hca','html','jpg','js','json','otf','plist','png','ttc','ttf','usm')}
        for entry in hashes:
            assert entry['sha256'] == storage.sha256(bundle['dict/'+entry['path']])
        dictionary = json.loads(bundle['dict/png/assets_dict.json'])
        assert [dictionary['directories'][i] + '/fixture.PNG' for i in dictionary['files']['fixture.PNG']] == ['./assets/image/fixture.PNG']
        assert not list((tmp_path/'out/dict').rglob('*.json'))
        for name, raw in bundle.items():
            if name.endswith('.json') and name != 'quest/8.json':
                assert raw == json.dumps(json.loads(raw), ensure_ascii=False, separators=(',', ':')).encode('utf-8'), name
        quest8.unlink(); quest.write_bytes(quest_core.serialize_quest(doc))
        for field, invalid in ((1, ''), (1, '陣' * 21), (2, '説' * 257), (1, '𠮷' * 11)):
            invalid_rows = copy.deepcopy(formation_rows)
            invalid_rows[0][field] = invalid
            formation.write_bytes(formation_bytes(invalid_rows))
            with pytest.raises(ValueError, match='UTF-16'):
                public_data.collect(tmp_path)
        arbitrary = copy.deepcopy(formation_rows)
        arbitrary[0][0], arbitrary[1][0] = '0', '42'
        formation.write_bytes(formation_bytes(arbitrary))
        actual = public_data.collect(tmp_path)['data/formation/formation.csv']
        assert list(csv.reader(io.StringIO(actual.decode('utf-8-sig'), newline=''))) == [formation_csv.HEADERS, *arbitrary]
        formation.write_bytes(original[formation])
        assert all(p.read_bytes()==data for p,data in original.items())
        assert not bridge.request('/api/public-data/export', {'filename':'test.zip','include_quests':True,'include_gacha':False,'rewards':None})['ok']
        doc['enemy_status']['5']['skill1'] = 99
        quest.write_bytes(quest_core.serialize_quest(doc))
        with pytest.raises(ValueError, match='Skill Master'):
            public_data.collect(tmp_path, include_quests=True)
    finally:
        bridge._close()


@pytest.mark.browser
def test_browser_metadata_and_public_export(tmp_path):
    from browser_support import chromium_path
    if not chromium_path():
        pytest.skip('Chromiumがありません')
    pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    from support import open_browser
    doc = {'clear_rewards': [], 'enemy_status': {'5': {'objecttype':0,'animationeffect':0,'attribute':0,'hp':10,'attack':1,'defense':1,'speed':0,'skill1':1,'skill2':0,'gold':0}},'wave1':{'placement':{'mode':'fixed','slots':{'1':{'bosstype':0,'id':5,'multi':[],'drop':{'1':{'probability':1,'count':1}}}}}}}
    doc['wave2'] = {'placement':{'mode':'auto','min_count':1,'max_count':1,'candidates':[{'id':5,'drop':{'1':{'probability':1,'count':1}},'bosstype':0},{'id':5,'drop':{'1':{'probability':1,'count':1}},'bosstype':0}]}}
    quest = tmp_path/'out/quest/7.json'
    quest.parent.mkdir(parents=True)
    quest.write_bytes(quest_core.serialize_quest(doc))
    native,play,browser,page,errors,requests = open_browser(tmp_path)
    try:
        page.locator('[data-route=quest]').click()
        page.locator('.quest-file-open').first.click()
        page.locator('[data-action=quest-metadata]').click()
        dialog = page.get_by_role('dialog',name='Quest分類・表示設定')
        expect(dialog).to_be_visible()
        dialog.locator('select[data-meta-field="0"]').select_option('1')
        dialog.locator('input[data-meta-field="1"]').fill('-2147483648')
        dialog.locator('select[data-meta-field="2"]').select_option('3')
        dialog.locator('select[data-meta-field="3"]').select_option('2')
        dialog.locator('select[data-meta-field="4"]').select_option('3')
        dialog.locator('[data-action=submit]').click()
        expect(dialog).not_to_be_visible()
        assert quest.read_bytes() == quest_core.serialize_quest(doc)
        page.locator('[data-action=doc-save]').click()
        expect(page.locator('[data-action=doc-save]')).to_be_disabled()
        saved = json.loads(quest.read_text())
        assert saved['enemy_status']['5']['objecttype'] == 1
        assert saved['enemy_status']['5']['animationeffect'] == -2147483648
        assert saved['wave1']['placement']['slots']['1']['bosstype'] == 3
        assert [row['bosstype'] for row in saved['wave2']['placement']['candidates']] == [2,3]
        page.locator('#quest-wave').select_option('wave2')
        page.locator('[data-enemy="1"]').click()
        expect(page.locator('#quest-status-bosstype')).to_have_value('3')
        page.locator('#quest-status-bosstype').select_option('0')
        page.locator('[data-action=doc-save]').click()
        expect(page.locator('[data-action=doc-save]')).to_be_disabled()
        saved = json.loads(quest.read_text())
        assert [row['bosstype'] for row in saved['wave2']['placement']['candidates']] == [2,0]
        assert not (tmp_path/'out/data/quest_metadata').exists()
        page.locator('[data-action=quest-clear-rewards]').click()
        reward_dialog = page.get_by_role('dialog',name='初回クリア報酬')
        for count in ('2','3'):
            reward_dialog.locator('[data-action=add-clear-reward]').click()
            reward_dialog.locator('[data-reward-id]').last.fill('1')
            reward_dialog.locator('[data-reward-count]').last.fill(count)
        reward_dialog.locator('[data-action=submit]').click()
        expect(reward_dialog).not_to_be_visible()
        page.locator('[data-action=doc-save]').click()
        expect(page.locator('[data-action=doc-save]')).to_be_disabled()
        assert json.loads(quest.read_text())['clear_rewards'] == [{'item_id':1,'count':2},{'item_id':1,'count':3}]
        page.locator('[data-route=home]').click()
        page.locator('[data-action=public-data-export]').click()
        dialog = page.get_by_role('dialog', name='公開データ出力')
        expect(dialog).to_contain_text('Name/Descriptionを含む内容を保持')
        expect(dialog.locator('#public-rewards')).to_have_count(0)
        dialog.locator('#public-quests').check()
        dialog.locator('#public-dictionaries').check()
        expect(dialog.locator('#public-rewards')).to_have_count(0)
        page.locator('[data-action=submit]').click()
        expect(page.locator('.dialog-error')).to_be_visible()
        assert not list((tmp_path/'exports').glob('*.zip'))
        assert not errors, errors
        assert not requests, requests
    finally:
        browser.close()
        play.stop()
        native._close()
