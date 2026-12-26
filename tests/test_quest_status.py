"""Current Quest schema: shared status by EnemyID, gold per enemy, no legacy import."""
from __future__ import annotations

from browser_support import chromium_path

import copy
import json
from decimal import Decimal
from pathlib import Path
import shutil

import pytest

from engines.quest import quest_core
from server.native_bridge import NativeBridge
from server.native_html import build_html

ROOT = Path(__file__).resolve().parents[1]


def fixture():
    return json.loads((ROOT / 'tests/fixtures/quest/101.json').read_text(encoding='utf-8'))


def errors(document):
    return {finding.code for finding in quest_core.validate_quest(document) if finding.severity == 'error'}


@pytest.mark.unit
@pytest.mark.compatibility
def test_quest_status_schema_valid_and_gold_is_per_enemy():
    document = fixture()
    assert not errors(document)
    document['wave2']['placement']['slots']['2']['id'] = 9001
    assert not errors(document)  # A second placement shares the same definition.
    document['enemy_status']['9001']['gold'] = 700
    raw = quest_core.serialize_quest(document)
    saved = quest_core.parse_json_bytes(raw)
    assert saved['enemy_status']['9001'] == {**fixture()['enemy_status']['9001'], 'gold': 700}
    assert saved['wave1']['placement']['slots']['1']['id'] == 9001
    assert saved['wave2']['placement']['slots']['2']['id'] == 9001
    assert 'gold' not in saved['wave1']['placement']['slots']['1']
    assert 'gold' not in saved['wave2']['placement']['slots']['2']


@pytest.mark.unit
@pytest.mark.parametrize('mutate,code', [
    (lambda d: d.pop('enemy_status'), 'QUEST_STATUS_REQUIRED'),
    (lambda d: d['enemy_status'].pop('9001'), 'QUEST_STATUS_REFERENCE'),
    (lambda d: d['enemy_status']['9001'].pop('gold'), 'QUEST_STATUS_MISSING_FIELD'),
    (lambda d: d['enemy_status']['9001'].update(gold=True), 'QUEST_GOLD_VALUE'),
    (lambda d: d['enemy_status']['9001'].update(gold=-1), 'QUEST_GOLD_VALUE'),
    (lambda d: d['enemy_status']['9001'].update(gold=4294967296), 'QUEST_GOLD_VALUE'),
    (lambda d: d['enemy_status'].update({'09001': {'gold': 1}}), 'QUEST_STATUS_ID'),
    (lambda d: d['enemy_status']['9001'].update({'__proto__': 3}), 'QUEST_STATUS_UNKNOWN_FIELD'),
    (lambda d: d['enemy_status']['9001'].pop('attribute'), 'QUEST_STATUS_MISSING_FIELD'),
    (lambda d: d['enemy_status']['9001'].update(skill1=''), 'QUEST_STATUS_MISSING_FIELD'),
    (lambda d: d['enemy_status']['9001'].update(skill2=None), 'QUEST_STATUS_MISSING_FIELD'),
    (lambda d: d['enemy_status']['9001'].update(hp=''), 'QUEST_STATUS_MISSING_FIELD'),
    (lambda d: d['enemy_status']['9001'].update(attack=True), 'QUEST_STATUS_NUMBER'),
    (lambda d: d['enemy_status']['9001'].update(speed=float('nan')), 'QUEST_SPEED_VALUE'),
    (lambda d: d['enemy_status']['9001'].update(speed=33), 'QUEST_SPEED_VALUE'),
    (lambda d: d['enemy_status']['9001'].update(speed=-1), 'QUEST_SPEED_VALUE'),
    (lambda d: d['enemy_status']['9001'].update(speed=3.0), 'QUEST_SPEED_VALUE'),
    (lambda d: d['enemy_status']['9001'].update(defense=-1), 'QUEST_STATUS_NUMBER'),
])
def test_status_invalid_values_rejected(mutate, code):
    document = fixture()
    mutate(document)
    assert code in errors(document)
    with pytest.raises(quest_core.QuestError):
        quest_core.serialize_quest(document)


@pytest.mark.unit
@pytest.mark.compatibility
def test_status_fixed_values_and_decimal_roundtrip():
    document = fixture()
    document['enemy_status']['9001'].update(
        speed=32, defense=Decimal('1.0000000001'), attribute=3, skill1='fireball', skill2=0)
    encoded = quest_core.serialize_quest(document)
    assert b'\n' not in encoded and b': ' not in encoded and b', ' not in encoded
    assert b'"defense":1.0000000001' in encoded
    saved = quest_core.parse_json_bytes(encoded)
    assert saved['enemy_status']['9001']['speed'] == 32
    assert saved['enemy_status']['9001']['defense'] == Decimal('1.0000000001')
    assert saved['enemy_status']['9001']['attribute'] == 3
    assert saved['enemy_status']['9001']['skill1'] == 'fireball'
    assert set(saved['enemy_status']['9001']) == set(quest_core.ENEMY_STATUS_FIELDS)
    status = document['enemy_status']['9001']
    status.update(hp=5_000_000_000, attack=Decimal('3.4028234e38'), skill1=0, skill2=0)
    assert not errors(document)
    status['attack'] = Decimal('3.5e38')
    assert 'QUEST_STATUS_NUMBER' in errors(document)
    status.update(attack=1, skill1=101, skill2=101)
    assert 'QUEST_SKILL_DUPLICATE' in errors(document)
    status['skill2'] = 0
    assert not errors(document)
    for invalid in ('0', '9007199254740992', '9007199254740990.9'):
        with pytest.raises(quest_core.QuestError): quest_core.count_from_text(invalid)
    assert quest_core.count_from_text(str(quest_core.MAX_AMOUNT)) == quest_core.MAX_AMOUNT
    drop = next(iter(document['wave1']['placement']['slots']['1']['drop'].values()))
    drop['count'] = quest_core.MAX_AMOUNT + 1
    assert 'QUEST_DROP_COUNT' in errors(document)
    drop['count'] = quest_core.MAX_AMOUNT
    assert 'QUEST_REWARD_CAPACITY' in errors(document)



@pytest.mark.unit
def test_status_is_required_but_empty_quest_template_includes_it():
    document = quest_core.empty_quest()
    assert 'enemy_status' in document
    assert 'QUEST_STATUS_REQUIRED' not in errors(document)
    assert 'QUEST_STATUS_REQUIRED' in errors({'wave1': copy.deepcopy(document['wave1'])})


@pytest.mark.integration
def test_quest_save_rejects_missing_definition_and_preserves_previous_file(tmp_path):
    bridge = NativeBridge(tmp_path)
    path = 'out/quest/5.json'
    source = fixture()
    first = bridge.request('/api/document/save', {'tool': 'quest', 'path': path, 'data': source})
    assert first['ok'], first
    before = (tmp_path / path).read_bytes()
    broken = fixture()
    broken['enemy_status'].pop('9001')
    saved = bridge.request('/api/document/save', {'tool': 'quest', 'path': path, 'data': broken,
                           'expected_sha256': first['data']['sha256'], 'overwrite': True})
    assert saved['ok'] is False
    assert (tmp_path / path).read_bytes() == before
    # Null is forbidden for display values, including unused enemy definitions.
    for field, row_path in (('animationeffect', ('enemy_status','9001')), ('bosstype', ('wave1','placement','slots','1'))):
        invalid = copy.deepcopy(source)
        row = invalid
        for key in row_path:
            row = row[key]
        row[field] = None
        assert not bridge.request('/api/quest/json-check', {'text':json.dumps(invalid)})['ok']
        assert not bridge.request('/api/document/save', {'tool':'quest','path':path,'data':invalid,'expected_sha256':first['data']['sha256'],'overwrite':True})['ok']
        assert (tmp_path/path).read_bytes() == before
    # Check the original token, not the already-rounded browser Number.
    raw = before.decode('utf-8').replace('"count":1', '"count":9007199254740990.9', 1)
    assert not bridge.request('/api/quest/json-check', {'text': raw})['ok']
    assert bridge.request('/api/quest/json-check', {'text': before.decode('utf-8')})['ok']
    (tmp_path / path).write_text(raw, encoding='utf-8')
    opened = bridge.request('/api/document/open', {'tool':'quest','path':path})
    assert opened['ok'], opened
    drop = next(iter(opened['data']['data']['wave1']['placement']['slots']['1']['drop'].values()))
    assert drop['count'] == '9007199254740990.9'
    assert not bridge.request('/api/document/save', {'tool':'quest','path':path,'data':opened['data']['data'], 'expected_sha256':opened['data']['sha256'],'overwrite':True})['ok']
    assert (tmp_path / path).read_text(encoding='utf-8') == raw
    bridge._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_quest_status_gui_gold_and_custom_fields(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    service = NativeBridge(tmp_path)
    original = fixture()
    original['enemy_status']['9001']['skill1'] = ' 11 \n'
    original['enemy_status']['9001']['skill2'] = '12'
    file = tmp_path / 'out/quest/101.json'
    file.write_text(json.dumps(original, ensure_ascii=False), encoding='utf-8')
    with playwright.sync_playwright() as p:
        browser = p.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width': 1440, 'height': 900})
            errors_seen = []
            network = []
            page.on('pageerror', lambda error: errors_seen.append(str(error)))
            page.on('request', lambda request: network.append(request.url))
            page.expose_binding('native_request', lambda source, path, data=None: service.request(path, data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.locator('[data-route=quest]').click()
            page.locator('[data-file="out/quest/101.json"]').click()
            page.locator('#quest-grid [data-quest-slot="1"]').click()
            expect(page.locator('[data-inline-status="gold"]')).to_have_value('10')
            page.locator('[data-inline-status="gold"]').fill('250')
            page.locator('[data-inline-status="gold"]').dispatch_event('change')
            page.locator('[data-inline-status="attribute"]').select_option('3')
            page.locator('[data-inline-status="speed"]').select_option('32')
            assert page.evaluate("state.doc.data.enemy_status['9001'].gold") == 250
            page.locator('[data-action=doc-save]').click()
            expect(page.locator('[data-action=doc-save]')).to_be_disabled()
            saved = json.loads(file.read_text(encoding='utf-8'))
            assert saved['enemy_status']['9001']['gold'] == 250
            assert saved['enemy_status']['9001']['attribute'] == 3
            assert saved['enemy_status']['9001']['speed'] == 32
            assert 'gold' not in saved['wave1']['placement']['slots']['1']
            page.locator('[data-action=quest-status-index]').click()
            expect(page.locator('[data-status-id="9001"]')).to_contain_text('250')
            assert page.locator('#modal-host [data-action=cancel]').count()==0
            page.locator('[data-status-id="9001"]').click()
            expect(page.locator('#quest-status-skill1')).to_have_value(' 11 ')
            page.locator('#quest-status-gold').fill('251')
            page.locator('#modal-host [data-action=submit]').click()
            assert page.evaluate("state.doc.data.enemy_status['9001'].skill1") == ' 11 \n'
            assert page.evaluate("state.doc.data.enemy_status['9001'].skill2") == '12'
            assert page.evaluate("state.doc.data.enemy_status['9001'].gold") == 251
            assert not errors_seen, errors_seen
            assert not network, network
        finally:
            browser.close()
    service._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_new_quest_enemy_creates_status_and_wave_reorder_preserves_it(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    sprites=tmp_path/'assets/image/character/sprite'
    sprites.mkdir(parents=True)
    (sprites/'mini_42_l.ExportJson').write_text('{}',encoding='utf-8')
    service = NativeBridge(tmp_path)
    with playwright.sync_playwright() as p:
        browser = p.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width': 1440, 'height': 900})
            failures = []
            page.on('pageerror', lambda error: failures.append(str(error)))
            page.expose_binding('native_request', lambda source,path,data=None:service.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.locator('[data-route=quest]').click()
            page.locator('[data-action=new-quest]').click()
            # Add a status definition first; new enemies are selected from a picker.
            page.evaluate('''() => { state.doc.data.enemy_status['42']={}; }''')
            page.locator('[data-quest-slot="1"]').click()
            page.locator('#quest-pick-list [data-pick-enemy="42"]').click()
            expect(page.locator('[data-inline-status="gold"]')).to_have_value('')
            for key,value in {'objecttype':'0','animationeffect':'','attribute':'0','hp':'100','attack':'20','defense':'10',
                              'speed':'5','skill1':'11','skill2':'12','gold':'0'}.items():
                item=page.locator(f'[data-inline-status="{key}"]')
                if key in ('attribute','speed','objecttype'):
                    item.select_option(value)
                else:
                    item.fill(value)
                    item.dispatch_event('change')
            page.locator('[data-action=quest-copy-wave]').click()
            page.locator('[data-action=quest-wave-up]').click()
            page.locator('[data-action=doc-save]').click()
            path = tmp_path / 'out/quest/1.json'
            doc = json.loads(path.read_text(encoding='utf-8'))
            assert doc['enemy_status']['42'] == {'objecttype':0,'animationeffect':0,'attribute':0,'hp':100,'attack':20,
                                               'defense':10,'speed':5,'skill1':11,'skill2':12,'gold':0}
            assert 'wave2' in doc
            assert not failures, failures
        finally:
            browser.close()
    service._close()


@pytest.mark.unit
@pytest.mark.compatibility
def test_integrated_classification_display_contract():
    """All fields are mandatory; no null values are permitted."""
    doc = fixture()
    status = doc['enemy_status']['9001']
    status['objecttype'] = 1
    doc['wave1']['placement']['slots'] = {'1': {'id':9001, 'multi':[2,3], 'drop':{'301':{'probability':0.5,'count':1}}, 'bosstype':2}}
    doc['wave2']['placement'] = {'mode':'auto','min_count':1,'max_count':1,'candidates':[
        {'id':9001,'drop':{'301':{'probability':0.5,'count':1}},'bosstype':v} for v in (3,0,0,1,2)]}
    for row in (doc['wave1']['placement']['slots']['1'],doc['wave2']['placement']['candidates'][0]):
        original = row['drop']
        for invalid in ({}, {'301':{'probability':0,'count':1}}):
            row['drop'] = invalid
            assert errors(doc)
        row['drop'] = original
    for effect in (-2147483648, -1, 0, 2147483647):
        status['animationeffect'] = effect
        saved = quest_core.parse_json_bytes(quest_core.serialize_quest(doc))
        assert saved == doc
        assert [row['bosstype'] for row in saved['wave2']['placement']['candidates']] == [3,0,0,1,2]
    # Reject even unused enemy definitions; never turn unsupported classifications into normal enemies.
    doc['enemy_status']['9999'] = dict(status)
    for bad in (None, True, '0', 0.0, -1, 3, 4, 5, 6, 7):
        doc['enemy_status']['9999']['objecttype'] = bad
        assert errors(doc)
    doc['enemy_status']['9999']['objecttype'] = 0
    for bad in (None, -2147483649, 2147483648, True, '0', 0.0, ''):
        doc['enemy_status']['9999']['animationeffect'] = bad
        assert errors(doc)
    doc['enemy_status']['9999']['animationeffect'] = 0
    for field in ('objecttype','animationeffect'):
        invalid = copy.deepcopy(doc)
        del invalid['enemy_status']['9999'][field]
        assert 'QUEST_STATUS_MISSING_FIELD' in errors(invalid)
    for placement in (doc['wave1']['placement']['slots']['1'],doc['wave2']['placement']['candidates'][0]):
        original = placement.pop('bosstype')
        assert 'QUEST_REQUIRED' in errors(doc)
        for bad in (None, True, '1', 1.0, -1, 4):
            placement['bosstype'] = bad
            assert 'QUEST_BOSSTYPE' in errors(doc)
        placement['bosstype'] = original
    doc['wave1']['placement']['slots']['4'] = {'id':9001,'multi':[],'drop':{},'bosstype':0}
    assert 'QUEST_CHEST_COUNT' in errors(doc)
    del doc['wave1']['placement']['slots']['4']
    doc['wave2']['placement']['max_count'] = 2
    assert 'QUEST_CHEST_COUNT' in errors(doc)
    doc['wave2']['placement']['max_count'] = 1
    assert not errors(doc)
    for field in ('objecttype', 'animationeffect', 'bosstype'):
        text = quest_core.serialize_quest(doc).decode()
        token = f'"{field}":'
        pos = text.index(token)
        text = text[:pos] + token + '0, ' + text[pos:]
        with pytest.raises(quest_core.DuplicateKeyError):
            quest_core.parse_json_bytes(text.encode())
    invalid = copy.deepcopy(doc)
    invalid['enemy_status']['9001']['bosstype'] = 0
    assert 'QUEST_STATUS_UNKNOWN_FIELD' in errors(invalid)
    invalid = copy.deepcopy(doc)
    invalid['wave2']['placement']['candidates'][0]['objecttype'] = 0
    assert 'QUEST_AUTO_CANDIDATE_UNKNOWN' in errors(invalid)


@pytest.mark.integration
def test_integrated_values_are_not_silently_normalized_on_open(tmp_path):
    bridge = NativeBridge(tmp_path)
    path = 'out/quest/1.json'
    raw = quest_core.serialize_quest(fixture()).decode().replace('"objecttype":0', '"objecttype":0.0', 1)
    raw = raw.replace('"bosstype":0', '"bosstype":1.0', 1)
    source = tmp_path/path
    source.write_text(raw, encoding='utf-8')
    try:
        assert not bridge.request('/api/quest/json-check', {'text':raw})['ok']
        result = bridge.request('/api/document/open', {'tool':'quest','path':path})
        assert result['ok'], result
        doc = result['data']['data']
        assert doc['enemy_status']['9001']['objecttype'] == '0.0'
        assert doc['wave1']['placement']['slots']['1']['bosstype'] == '1.0'
        assert not bridge.request('/api/document/save', {'tool':'quest','path':path,'data':doc,'overwrite':True,'expected_sha256':result['data']['sha256']})['ok']
        assert source.read_text(encoding='utf-8') == raw
    finally:
        bridge._close()
