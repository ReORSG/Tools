"""Quest random generator: schema, reproducibility, I/O and browser workflow."""
from __future__ import annotations

from browser_support import chromium_path

import copy
import json
import shutil
from pathlib import Path

import pytest

from engines.quest.quest_core import validate_quest, parse_json_bytes
from server.native_bridge import NativeBridge
from server.quest_random import preview, create
from server.native_html import build_html


def sprites(root: Path, *ids: int) -> None:
    folder = root / 'assets/image/character/sprite'
    folder.mkdir(parents=True, exist_ok=True)
    for enemy_id in ids:
        (folder / f'mini_{enemy_id}_l.ExportJson').write_text('{}', encoding='utf-8')


def options(**overrides):
    raw = {'objecttype':0,'animationeffect':0,'bosstype':0,
        'wave_count': 5, 'quest_count': 3, 'mode': 'fixed',
        'min_count': 2, 'max_count': 6, 'enemy_ids': [],
        'seed': 14532, 'attributes': [0, 1, 2, 3],
        'ranges': {'hp': [100, 250], 'attack': [10, 50], 'defense': [1, 25],
                   'speed': [0, 32], 'gold': [3, 35], 'skill1': [0, 0], 'skill2': [0, 0]},
    }
    raw.update(overrides)
    return raw


def response_ok(reply):
    assert reply['ok'], reply
    return reply['data']


@pytest.mark.integration
def test_fixed_generation_valid_ranges_and_same_id_shared_across_waves(tmp_path):
    sprites(tmp_path, 2, 7, 101)
    request = options(enemy_ids=[2, 7], min_count=5, max_count=8, wave_count=10)
    plan = preview(tmp_path, request)
    assert plan['enemy_pool_count'] == 2
    assert len(plan['waves']) == 10
    assert preview(tmp_path, request)['document'] == plan['document']
    document = plan['document']
    assert not [f for f in validate_quest(document) if f.severity == 'error']
    ids = set()
    for wave_number in range(1, 11):
        placement = document[f'wave{wave_number}']['placement']
        assert placement['mode'] == 'fixed'
        assert 5 <= len(placement['slots']) <= 8
        assert len(placement['slots']) == len(set(placement['slots']))
        assert all(1 <= int(slot) <= 9 for slot in placement['slots'])
        for item in placement['slots'].values():
            assert item['multi'] == [] and item['drop'] == {}
            ids.add(item['id'])
    assert ids == {2, 7}
    for enemy_id, status in document['enemy_status'].items():
        assert int(enemy_id) in ids
        assert 100 <= status['hp'] <= 250
        assert 10 <= status['attack'] <= 50
        assert 1 <= status['defense'] <= 25
        assert 0 <= status['speed'] <= 32
        assert 3 <= status['gold'] <= 35
        assert status['skill1'] == status['skill2'] == 0
        assert status['attribute'] in (0, 1, 2, 3)
    assert all(row['objecttype']==0 and row['animationeffect'] == 0 for row in document['enemy_status'].values())
    for key in ('objecttype','animationeffect','bosstype'):
        invalid = dict(request, **{key:True})
        with pytest.raises(ValueError): preview(tmp_path, invalid)
    for key in ('animationeffect', 'bosstype'):
        with pytest.raises(ValueError): preview(tmp_path, dict(request, **{key:None}))
    with pytest.raises(ValueError, match='objecttype'):
        preview(tmp_path, dict(request, objecttype=None))
    with pytest.raises(ValueError, match='宝箱'):
        preview(tmp_path, dict(request, objecttype=1))
    box_config = dict(request, objecttype=2, animationeffect=-2147483648, bosstype=3, min_count=1, max_count=1)
    with pytest.raises(ValueError, match='正の重み'):
        preview(tmp_path, box_config)
    item_path = tmp_path/'out/data/item/offline_item_master.csv'
    item_path.parent.mkdir(parents=True, exist_ok=True)
    item_path.write_text('ID,Name,IconFileName\n301,素材,\n', encoding='utf-8')
    box_config.update(drop_rules=[{'item_id':301,'probability_percent':[0,100],'count':[1,1]}],drop_count=[10,10],clear_rewards=[{'item_id':301,'count':2}])
    box = preview(tmp_path, box_config)['document']
    assert box['clear_rewards'] == box_config['clear_rewards']
    assert all(row['drop']['301']['probability']>0 for name,w in box.items() if name.startswith('wave') for row in w['placement']['slots'].values())
    assert all(row['objecttype']==2 and row['animationeffect']==-2147483648 for row in box['enemy_status'].values())
    assert all(row['bosstype']==3 for name,w in box.items() if name.startswith('wave') for row in w['placement']['slots'].values())
    from server import extra_masters
    from server.master_paths import default_master_path
    skill = tmp_path / default_master_path('skill')
    skill.parent.mkdir(parents=True, exist_ok=True)
    skill.write_bytes(extra_masters.csv_bytes('skill', [[str(i),'','','ENEMY_ONE_ATTACK','','1','0','0'] for i in (11, 19)]))
    request['ranges'].update(skill1=[11, 19], skill2=[11, 19])
    selected = preview(tmp_path, request)
    for status in selected['document']['enemy_status'].values():
        assert {status['skill1'], status['skill2']} == {11, 19}
    request['ranges'].update(skill1=[11, 11], skill2=[11, 11])
    with pytest.raises(ValueError, match='組み合わせ'): preview(tmp_path, request)
    request['ranges'].update(skill1=[12, 18], skill2=[0, 0])
    with pytest.raises(ValueError, match='候補'): preview(tmp_path, request)



@pytest.mark.integration
def test_auto_generation_valid_and_seed_changes_distribution(tmp_path):
    sprites(tmp_path, *range(1, 20))
    params = options(mode='auto', min_count=2, max_count=5, wave_count=10,
                     attributes=[3], ranges={**options()['ranges'], 'speed': [32, 32]})
    plan = preview(tmp_path, params)
    for number in range(1, 11):
        placement = plan['document'][f'wave{number}']['placement']
        assert placement['mode'] == 'auto'
        assert placement['min_count'] == 2 and placement['max_count'] == 5
        assert 2 <= len(placement['candidates']) <= 5
        assert len({e['id'] for e in placement['candidates']}) == len(placement['candidates'])
    assert all(s['attribute'] == 3 and s['speed'] == 32
               for s in plan['document']['enemy_status'].values())
    changed = preview(tmp_path, options(**{**params, 'seed': 14533}))
    assert changed['document'] != plan['document']
    assert not [f for f in validate_quest(plan['document']) if f.severity == 'error']


@pytest.mark.integration
def test_preview_does_not_write_and_bulk_does_not_overwrite(tmp_path):
    sprites(tmp_path, 11, 12, 13)
    bridge = NativeBridge(tmp_path)
    try:
        config = options(quest_count=4, wave_count=2)
        planned = response_ok(bridge.request('/api/quest/random/preview', config))
        assert planned['paths'] == [f'out/quest/{n}.json' for n in range(1, 5)]
        assert not (tmp_path/'out/quest/1.json').exists()
        created = response_ok(bridge.request('/api/quest/random/create',
                                              {'config': config, 'revision': planned['revision'], 'pool_revision': planned['pool_revision']}))
        assert created['count'] == 4
        assert len(created['index']['items']) == 4
        assert parse_json_bytes((tmp_path/planned['paths'][0]).read_bytes()) == planned['document']
        original = (tmp_path/planned['paths'][0]).read_bytes()
        replay = bridge.request('/api/quest/random/create',
                                {'config': config, 'revision': planned['revision'], 'pool_revision': planned['pool_revision']})
        assert not replay['ok'] and '再確認' in replay['detail']
        assert original == (tmp_path/planned['paths'][0]).read_bytes()
        nxt = response_ok(bridge.request('/api/quest/random/preview', options(quest_count=1)))
        assert nxt['paths'] == ['out/quest/5.json']
    finally:
        bridge._close()


@pytest.mark.integration
@pytest.mark.parametrize('patch', [
    {'wave_count': 0}, {'wave_count': 11}, {'quest_count': 101},
    {'min_count': 0}, {'max_count': 10}, {'min_count': 5, 'max_count': 3},
    {'attributes': []}, {'attributes': [0, 0]}, {'attributes': [4]},
    {'enemy_ids': [999]}, {'enemy_ids': [1, 1]}, {'seed': -1},
    {'ranges': {**options()['ranges'], 'hp': [8, 2]}},
    {'ranges': {**options()['ranges'], 'speed': [0, 33]}},
    {'ranges': {**options()['ranges'], 'skill1': [-1, 4]}},
    {'ranges': {**options()['ranges'], 'attack': [0.5, 20]}},
])
def test_invalid_conditions_rejected_before_writes(tmp_path, patch):
    sprites(tmp_path, 1, 2, 3)
    bridge = NativeBridge(tmp_path)
    try:
        reply = bridge.request('/api/quest/random/preview', options(**patch))
        assert reply['ok'] is False, reply
        assert not list((tmp_path/'out/quest').glob('*.json'))
    finally:
        bridge._close()


@pytest.mark.integration
def test_no_sprite_source_is_not_fabricated(tmp_path):
    bridge = NativeBridge(tmp_path)
    try:
        reply = bridge.request('/api/quest/random/preview', options())
        assert reply['ok'] is False
        assert '敵素材' in reply['detail']
    finally:
        bridge._close()


@pytest.mark.integration
def test_create_refuses_stale_plan_and_preserves_existing(tmp_path):
    sprites(tmp_path, 1, 2, 3)
    bridge = NativeBridge(tmp_path)
    try:
        plan = response_ok(bridge.request('/api/quest/random/preview', options()))
        folder = tmp_path/'out/quest'
        folder.mkdir(parents=True, exist_ok=True)
        existing = folder/'1.json'
        existing.write_text('{"sentinel":true}', encoding='utf-8')
        reply = bridge.request('/api/quest/random/create',
                               {'config': options(), 'revision': plan['revision'], 'pool_revision': plan['pool_revision']})
        assert not reply['ok']
        assert json.loads(existing.read_text()) == {'sentinel': True}
        assert list(folder.glob('*.json')) == [existing]
    finally:
        bridge._close()


@pytest.mark.integration
def test_enemy_asset_changes_invalidate_previous_preview(tmp_path):
    sprites(tmp_path, 1, 2, 3)
    service = NativeBridge(tmp_path)
    try:
        request = options()
        plan = response_ok(service.request('/api/quest/random/preview', request))
        sprites(tmp_path, 4)
        result = service.request('/api/quest/random/create',
            {'config': request, 'revision': plan['revision'], 'pool_revision': plan['pool_revision']})
        assert not result['ok'] and '敵素材' in result['detail']
        assert not list((tmp_path/'out/quest').glob('*.json'))
    finally:
        service._close()


@pytest.mark.integration
def test_fixed_generation_respects_allowed_slots_and_rejects_too_few(tmp_path):
    sprites(tmp_path, 1, 2, 3)
    request = options(wave_count=10, min_count=1, max_count=3, slots=[7, 8, 9])
    plan = preview(tmp_path, request)
    for i in range(1, 11):
        assert set(plan['document'][f'wave{i}']['placement']['slots']) <= {'7','8','9'}
    with pytest.raises(ValueError, match='配置マス数'):
        preview(tmp_path, options(slots=[9]))


@pytest.mark.integration
def test_batch_atomic_cleanup_on_write_failure(tmp_path, monkeypatch):
    sprites(tmp_path, 1, 2, 3)
    from server import quest_random
    plan = preview(tmp_path, options())
    original_open = Path.open
    def broken_open(self, mode='r', *args, **kwargs):
        if self.name == '2.json' and mode == 'xb':
            raise OSError('test disk failure')
        return original_open(self, mode, *args, **kwargs)
    monkeypatch.setattr(Path, 'open', broken_open)
    with pytest.raises(OSError, match='test disk failure'):
        quest_random.create(tmp_path, options(), plan['revision'], plan['pool_revision'])
    folder = tmp_path/'out/quest'
    assert folder.is_dir()
    assert list(folder.glob('*.json')) == []


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_generator_preview_then_bulk_and_editor(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    sprites(tmp_path, 1, 2, 3, 4)
    service = NativeBridge(tmp_path)
    with playwright.sync_playwright() as play:
        browser = play.chromium.launch(headless=True, executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width':1400,'height':900})
            errors=[]; requests=[]
            page.on('pageerror',lambda error:errors.append(str(error)))
            page.on('request',lambda req:requests.append(req.url))
            page.expose_binding('native_request',lambda src,path,data=None:service.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=quest]').click()
            page.locator('[data-action=quest-random]').click()
            page.locator('#random-objecttype').select_option('0')
            expect(page.locator('#random-waves')).to_be_visible()
            for bound in ('min', 'max'):
                speed = page.locator(f'[data-range="speed"][data-end="{bound}"]')
                expect(speed.locator('option[value="0"]')).to_have_text('SS9 (0)')
                expect(speed.locator('option[value="32"]')).to_have_text('F- (32)')
                expect(speed.locator('option')).to_have_count(33)
            page.locator('#random-waves').fill('4')
            page.locator('#random-quests').fill('3')
            page.locator('#random-min-count').fill('2')
            page.locator('#random-max-count').fill('2')
            page.locator('[data-action=random-preview]').click()
            expect(page.locator('#random-status')).to_contain_text('確認済み', timeout=10000)
            expect(page.locator('#random-result')).to_contain_text('Wave 4')
            page.locator('[data-action=submit]').click()
            expect(page.locator('[data-quest-item]')).to_have_count(3,timeout=12000)
            for num in (1,2,3):
                quest = json.loads((tmp_path/f'out/quest/{num}.json').read_text())
                assert len([k for k in quest if k.startswith('wave')]) == 4
            page.locator('[data-action=quest-random]').click()
            page.locator('#random-objecttype').select_option('0')
            page.locator('#random-output').select_option('editor')
            page.locator('[data-action=random-preview]').click()
            expect(page.locator('#random-status')).to_contain_text('確認済み',timeout=10000)
            page.locator('[data-action=submit]').click()
            expect(page.locator('#editor')).to_contain_text('out/quest/4.json', timeout=10000)
            assert page.evaluate('state.dirty') is True
            assert not (tmp_path/'out/quest/4.json').exists()
            assert not errors, errors
            assert not requests, requests
        finally:
            browser.close()
    service._close()


def preset_conditions(**patch):
    config = options(enemy_ids=[1, 3], slots=[4, 5, 6], max_count=3,
                     attributes=[1, 3], drop_count=[0, 2],
                     drop_rules=[{'item_id': 301, 'probability_percent': [12.34, 56.78], 'count': [2, 5]}],
                     item_master_path='out/data/item/offline_item_master.csv', **patch)
    del config['seed'], config['quest_count']
    return config


@pytest.mark.integration
def test_random_presets_persist_validate_and_protect_external_changes(tmp_path):
    from server.quest_random_presets import FILE
    path = tmp_path / FILE
    conditions = preset_conditions(clear_rewards=[{'item_id':301,'count':2},{'item_id':301,'count':3}])
    service = NativeBridge(tmp_path)
    try:
        initial = response_ok(service.request('/api/quest/random/presets'))
        assert initial == {'presets': [], 'sha256': None} and not path.exists()
        def change(action, name, sha256, **values):
            return service.request('/api/quest/random/presets/change',
                                   {'action': action, 'name': name, 'expected_sha256': sha256, **values})
        # Registration does not require the game assets or produce quest files.
        first = response_ok(change('add', '初級', None, conditions=conditions))
        original = path.read_bytes()
        raw_json = original
        assert raw_json == json.dumps(json.loads(raw_json), ensure_ascii=False, separators=(',', ':')).encode('utf-8')
        assert first['presets'] == [{'name': '初級', 'conditions': conditions}]
        assert not list((tmp_path/'out/quest').glob('*.json'))
        assert not change('add', '初級', first['sha256'], conditions=conditions)['ok']
        for invalid in ({**conditions, 'enemy_ids': [1, 1]},
                        {**conditions, 'drop_count': [4, 0]},
                        {**conditions, 'item_master_path': 'out/../outside.csv'},
                        {**conditions, 'seed': 0}):
            assert not change('add', '不正', first['sha256'], conditions=invalid)['ok']
        assert path.read_bytes() == original
        second = response_ok(change('add', '上級', first['sha256'], conditions={**conditions, 'wave_count': 7}))
        assert (tmp_path/second['backup']).read_bytes() == original
        assert not change('delete', '初級', first['sha256'])['ok']
        # A valid preset may reference assets not yet installed; generation must still refuse them.
        assert not service.request('/api/quest/random/preview', {**conditions, 'seed': 1, 'quest_count': 1})['ok']
        sprites(tmp_path, 1, 3)
        master = tmp_path / conditions['item_master_path']
        master.parent.mkdir(parents=True, exist_ok=True)
        master.write_text('ID,Name,IconFileName\n301,素材,\n', encoding='utf-8')
        planned = response_ok(service.request('/api/quest/random/preview', {**conditions, 'seed': 1, 'quest_count': 1}))
        assert set(planned['document']['enemy_status']) <= {'1', '3'}
        assert planned['document']['clear_rewards'] == conditions['clear_rewards']
        updated = response_ok(change('update', '初級', second['sha256'], conditions={**conditions, 'wave_count': 2}))
        assert updated['presets'][0]['conditions']['wave_count'] == 2
        before_rename = path.read_bytes()
        assert not change('update', '初級', updated['sha256'], new_name='上級', conditions=conditions)['ok']
        assert path.read_bytes() == before_rename
        renamed = response_ok(change('update', '初級', updated['sha256'], new_name='初級・改', conditions=updated['presets'][0]['conditions']))
        assert [row['name'] for row in renamed['presets']] == ['初級・改', '上級']
        assert (tmp_path/renamed['backup']).read_bytes() == before_rename
        assert not change('update', '初級', renamed['sha256'], conditions=conditions)['ok']
        deleted = response_ok(change('delete', '上級', renamed['sha256']))
        assert [row['name'] for row in deleted['presets']] == ['初級・改']
        # Invalid external content must be reported, not silently discarded or overwritten.
        saved_bytes = path.read_bytes()
        path.write_bytes(b'{invalid')
        assert not service.request('/api/quest/random/presets')['ok']
        assert not change('add', '別名', deleted['sha256'], conditions=conditions)['ok']
        assert path.read_bytes() == b'{invalid'
        path.write_bytes(saved_bytes)
    finally:
        service._close()
    reopened = NativeBridge(tmp_path)
    try:
        assert response_ok(reopened.request('/api/quest/random/presets'))['presets'] == deleted['presets']
    finally:
        reopened._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_random_preset_register_select_apply_and_manage(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    sprites(tmp_path, 1, 2, 3)
    master = tmp_path / 'out/data/item/offline_item_master.csv'
    master.parent.mkdir(parents=True, exist_ok=True)
    master.write_text('ID,Name,IconFileName\n301,素材,\n', encoding='utf-8')
    service = NativeBridge(tmp_path)
    with playwright.sync_playwright() as play:
        browser = play.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width': 1200, 'height': 800})
            errors = []
            page.on('pageerror', lambda error: errors.append(str(error)))
            page.on('dialog', lambda dialog: dialog.accept())
            page.expose_binding('native_request', lambda src, path, data=None: service.request(path, data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.locator('[data-route=quest]').click()
            page.locator('[data-action=quest-random]').click()
            page.locator('#random-objecttype').select_option('0')
            status = page.locator('#random-preset-status')
            select = page.locator('#random-preset-select')
            expect(status).to_contain_text('登録済みプリセットはありません')
            page.locator('#random-enemy-ids').fill('1,3')
            page.locator('#random-waves').fill('5')
            page.locator('#random-mode').select_option('auto')
            page.locator('[data-random-attribute="0"]').uncheck()
            page.locator('[data-range=hp][data-end=min]').fill('123')
            page.locator('[data-action=random-add-drop]').click()
            page.locator('[data-drop=id]').fill('301')
            page.locator('[data-drop=prob-min]').fill('12.34')
            page.locator('[data-drop=prob-max]').fill('56.78')
            page.locator('[data-drop=count-min]').fill('2')
            page.locator('[data-drop=count-max]').fill('5')
            page.locator('#random-drop-min').fill('0')
            page.locator('#random-drop-max').fill('2')
            page.locator('#random-master-path').select_option('out/data/item/offline_item_master.csv')
            page.locator('[data-action=random-preset-save-shortcut]').click()
            expect(page.locator('#random-preset-name')).to_be_focused()
            page.locator('#random-preset-name').fill('素材・初級')
            page.locator('[data-action=random-preset-add]').click()
            expect(status).to_contain_text('登録しました')
            expect(select).to_have_value('素材・初級')
            page.locator('[data-action=cancel]').click()
            page.locator('[data-action=quest-random]').click()
            page.locator('#random-objecttype').select_option('0')
            expect(status).to_contain_text('1件')
            select.select_option('素材・初級')
            page.locator('#random-quests').fill('2')
            page.locator('#random-seed').fill('12345')
            page.locator('[data-action=random-preset-enemy]').click()
            expect(page.locator('#random-enemy-ids')).to_have_value('1,3')
            expect(page.locator('#random-waves')).to_have_value('3')
            expect(page.locator('[data-drop-rule]')).to_have_count(0)
            page.locator('#random-enemy-ids').fill('2')
            page.locator('[data-action=random-preset-drop]').click()
            expect(page.locator('#random-enemy-ids')).to_have_value('2')
            expect(page.locator('[data-drop=prob-min]')).to_have_value('12.34')
            expect(page.locator('[data-drop=prob-max]')).to_have_value('56.78')
            expect(page.locator('[data-drop=count-min]')).to_have_value('2')
            expect(page.locator('[data-drop=count-max]')).to_have_value('5')
            expect(page.locator('#random-drop-min')).to_have_value('0')
            expect(page.locator('#random-drop-max')).to_have_value('2')
            page.locator('[data-action=random-preview]').click()
            expect(page.locator('#random-status')).to_contain_text('確認済み')
            page.locator('[data-action=random-preset-all]').click()
            expect(page.locator('[data-action=submit]')).to_be_disabled()
            expect(page.locator('#random-waves')).to_have_value('5')
            expect(page.locator('#random-mode')).to_have_value('auto')
            expect(page.locator('[data-random-attribute="0"]')).not_to_be_checked()
            expect(page.locator('[data-range=hp][data-end=min]')).to_have_value('123')
            expect(page.locator('#random-quests')).to_have_value('2')
            expect(page.locator('#random-seed')).to_have_value('12345')
            page.locator('[data-action=random-preview]').click()
            expect(page.locator('#random-status')).to_contain_text('確認済み')
            page.locator('[data-action=random-preset-save-shortcut]').click()
            page.locator('#random-preset-name').fill('別名')
            expect(page.locator('[data-action=submit]')).to_be_enabled()
            page.locator('[data-action=random-preset-add]').click()
            expect(status).to_contain_text('登録しました')
            select.select_option('素材・初級')
            page.locator('[data-action=random-preset-all]').click()
            page.locator('[data-action=random-preview]').click()
            expect(page.locator('#random-status')).to_contain_text('確認済み')
            page.locator('[data-action=submit]').click()
            expect(page.locator('[data-quest-item]')).to_have_count(2)
            assert not errors, errors
        finally:
            browser.close()
            service._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_dedicated_preset_manager_create_edit_copy_rename_and_protect_draft(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    from server.quest_random_presets import FILE
    sprites(tmp_path, 1, 2, 3)
    master = tmp_path / 'out/data/item/offline_item_master.csv'
    master.parent.mkdir(parents=True, exist_ok=True)
    master.write_text('ID,Name,IconFileName\n301,素材,\n', encoding='utf-8')
    service = NativeBridge(tmp_path)
    with playwright.sync_playwright() as play:
        browser = play.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width': 760, 'height': 650})
            errors, requests = [], []
            accept_confirm = False
            page.on('pageerror', lambda error: errors.append(str(error)))
            page.on('dialog', lambda dialog: dialog.accept() if accept_confirm else dialog.dismiss())
            def request(src, path, data=None):
                requests.append(path)
                return service.request(path, data)
            page.expose_binding('native_request', request)
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.locator('[data-route=quest]').click()
            page.locator('[data-action=quest-random-presets]').click()
            dialog = page.get_by_role('dialog', name='生成プリセット管理')
            status = dialog.locator('#random-preset-status')
            select = dialog.locator('#random-preset-select')
            name = dialog.locator('#random-preset-name')
            save = dialog.locator('[data-action=submit]')
            close = dialog.locator('[data-action=cancel]')
            enemy = dialog.locator('#random-enemy-ids')
            expect(status).to_contain_text('登録済みプリセットはありません')
            expect(save).to_be_disabled()
            expect(dialog.locator('#random-quests')).to_be_hidden()
            expect(dialog.locator('#random-seed')).to_be_hidden()
            expect(dialog.locator('#random-output')).to_be_hidden()
            expect(dialog.locator('[data-action=random-preview]')).to_be_hidden()
            name.fill('素材・初級')
            dialog.locator('#random-objecttype').select_option('0')
            dialog.locator('#random-enemy-search').fill('1')
            dialog.locator('[data-random-enemy="1"]').click()
            expect(enemy).to_have_value('1')
            expect(dialog.locator('[data-random-enemy="1"]')).to_have_attribute('aria-pressed', 'true')
            dialog.locator('[data-random-enemy="1"]').click()
            expect(enemy).to_have_value('')
            dialog.locator('[data-random-enemy="1"]').click()
            dialog.locator('#random-enemy-search').fill('3')
            dialog.locator('[data-random-enemy="3"]').click()
            expect(enemy).to_have_value('1,3')
            dialog.locator('#random-master-path').select_option('out/data/item/offline_item_master.csv')
            dialog.locator('#random-item-search').fill('素材')
            dialog.locator('[data-random-item="301"]').click()
            expect(dialog.locator('[data-drop=id]')).to_have_value('301')
            dialog.locator('[data-drop=prob-min]').fill('12.34')
            dialog.locator('[data-drop=prob-max]').fill('56.78')
            # Footer remains in the viewport after scrolling to advanced settings.
            dialog.locator('#random-waves').fill('5')
            dialog.locator('[data-range=hp][data-end=min]').fill('123')
            box = save.bounding_box()
            assert box and 0 <= box['y'] and box['y'] + box['height'] <= 650
            assert dialog.locator('.modal-content').evaluate('(node)=>node.scrollTop') > 0
            save.click()
            expect(status).to_contain_text('登録しました')
            expect(select).to_have_value('素材・初級')
            expect(save).to_be_disabled()
            assert not list((tmp_path/'out/quest').glob('*.json'))
            stored = json.loads((tmp_path/FILE).read_text(encoding='utf-8'))['presets'][0]
            assert stored['conditions']['enemy_ids'] == [1, 3]
            assert stored['conditions']['drop_rules'][0]['probability_percent'] == [12.34, 56.78]
            assert stored['conditions']['wave_count'] == 5
            assert 'quest_count' not in stored['conditions'] and 'seed' not in stored['conditions']
            # Invalid input is retained and does not write anything.
            enemy.fill('1,1')
            save.click()
            expect(dialog.locator('.dialog-error')).to_contain_text('重複')
            expect(enemy).to_have_value('1,1')
            assert json.loads((tmp_path/FILE).read_text(encoding='utf-8'))['presets'] == [stored]
            # Escape, switching selection, reload and new creation must protect unsaved edits.
            page.keyboard.press('Escape')
            expect(dialog).to_be_visible()
            select.select_option('')
            expect(select).to_have_value('素材・初級')
            expect(enemy).to_have_value('1,1')
            dialog.locator('[data-action=random-preset-new]').click()
            expect(enemy).to_have_value('1,1')
            dialog.locator('[data-action=random-preset-reload]').click()
            expect(enemy).to_have_value('1,1')
            enemy.fill('1,3')
            name.fill('素材・改')
            page.keyboard.press('Control+s')
            expect(status).to_contain_text('更新しました')
            expect(select).to_have_value('素材・改')
            expect(save).to_be_disabled()
            dialog.locator('[data-action=random-preset-copy]').click()
            expect(name).to_have_value('素材・改（複製）')
            expect(select).to_have_value('')
            expect(enemy).to_have_value('1,3')
            assert len(json.loads((tmp_path/FILE).read_text(encoding='utf-8'))['presets']) == 1
            name.fill('上級')
            enemy.fill('2')
            save.click()
            expect(status).to_contain_text('登録しました')
            # Selecting a stored record loads it, independent of the preceding draft.
            select.select_option('素材・改')
            expect(enemy).to_have_value('1,3')
            expect(dialog.locator('#random-waves')).to_have_value('5')
            select.select_option('上級')
            expect(enemy).to_have_value('2')
            # Stale revision must fail without losing draft fields or overwriting disk.
            external = response_ok(service.request('/api/quest/random/presets'))
            changed = response_ok(service.request('/api/quest/random/presets/change', {
                'action': 'add', 'name': '外部追加', 'expected_sha256': external['sha256'],
                'conditions': stored['conditions'],
            }))
            enemy.fill('3')
            save.click()
            expect(dialog.locator('.dialog-error')).to_contain_text('外部で変更')
            expect(enemy).to_have_value('3')
            assert response_ok(service.request('/api/quest/random/presets'))['sha256'] == changed['sha256']
            accept_confirm = True
            dialog.locator('[data-action=random-preset-reload]').click()
            expect(status).to_contain_text('3件')
            expect(enemy).to_have_value('2')
            dialog.locator('[data-action=random-preset-delete]').click()
            expect(status).to_contain_text('削除しました')
            expect(select).to_have_value('')
            expect(name).to_have_value('')
            close.click()
            expect(dialog).to_have_count(0)
            expect(page.locator('[data-action=quest-random-presets]')).to_be_focused()
            assert not any(path in ('/api/quest/random/preview', '/api/quest/random/create') for path in requests)
            assert not list((tmp_path/'out/quest').glob('*.json'))
            # Manager-created presets appear in generator on next open.
            page.locator('[data-action=quest-random]').click()
            page.locator('#random-objecttype').select_option('0')
            expect(page.locator('#random-preset-status')).to_contain_text('2件')
            page.locator('#random-preset-select').select_option('素材・改')
            page.locator('[data-action=random-preset-all]').click()
            expect(page.locator('#random-enemy-ids')).to_have_value('1,3')
            expect(page.locator('[data-drop=id]')).to_have_value('301')
            expect(page.locator('#random-waves')).to_have_value('5')
            # The generator may contain incomplete drafts; management must not validate or lose them.
            page.set_viewport_size({'width': 1280, 'height': 800})
            page.locator('#random-enemy-ids').fill('1,')
            page.locator('[data-drop=prob-min]').fill('')
            page.locator('#random-quests').fill('7')
            page.locator('#random-seed').fill('456')
            page.locator('#random-output').select_option('editor')
            page.locator('[data-action=random-preset-save-shortcut]').click()
            page.locator('#random-preset-name').fill('入力途中')
            page.locator('[data-action=random-preset-manage]').click()
            expect(dialog).to_be_visible()
            expect(name).to_have_value('素材・改')
            # Wide layout: the management pane stays fixed while conditions scroll independently.
            header_before = name.bounding_box()
            dialog.locator('[data-random-jump=status]').click()
            assert dialog.locator('#random-condition-form').evaluate('(node)=>node.scrollTop') > 0
            assert name.bounding_box() == header_before
            assert dialog.locator('.modal-content').evaluate('(node)=>node.scrollTop') == 0
            dialog.locator('[data-action=random-preset-new]').click()
            name.fill('生成中に作成')
            enemy.fill('2')
            save.click()
            expect(status).to_contain_text('登録しました')
            expect(close).to_have_text('生成画面に戻る')
            close.click()
            expect(page.get_by_role('dialog', name='クエストをランダム生成')).to_be_visible()
            expect(page.locator('#random-preset-select')).to_have_value('生成中に作成')
            expect(page.locator('#random-preset-name')).to_have_value('入力途中')
            expect(page.locator('#random-enemy-ids')).to_have_value('1,')
            expect(page.locator('[data-drop=prob-min]')).to_have_value('')
            expect(page.locator('#random-quests')).to_have_value('7')
            expect(page.locator('#random-seed')).to_have_value('456')
            expect(page.locator('#random-output')).to_have_value('editor')
            expect(page.locator('[data-action=submit]')).to_be_disabled()
            page.locator('[data-action=random-preset-enemy]').click()
            expect(page.locator('#random-enemy-ids')).to_have_value('2')
            expect(page.locator('#random-quests')).to_have_value('7')
            assert not any(path in ('/api/quest/random/preview', '/api/quest/random/create') for path in requests)
            assert not errors, errors
        finally:
            browser.close()
            service._close()
