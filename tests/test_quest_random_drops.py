"""Quest random Drop generation: JSON contract, CSV references and UI flows."""
from __future__ import annotations

from browser_support import chromium_path

import copy
import json
import shutil
from pathlib import Path

import pytest

from engines.quest.quest_core import parse_json_bytes, serialize_quest, validate_quest
from server.native_bridge import NativeBridge
from server.native_html import build_html
from server.quest_random import create, preview
from tests.test_quest_random_generation import options, sprites


DROP_RULES = [
    {'item_id': 301, 'probability_percent': [12.34, 38.76], 'count': [1, 4]},
    {'item_id': 302, 'probability_percent': [100, 100], 'count': [2, 2]},
]


def configured(**patch):
    config = options(wave_count=10, quest_count=2, min_count=1, max_count=2,
                     drop_rules=copy.deepcopy(DROP_RULES), drop_count=[3, 4])
    config.update(patch)
    return config


def entries(doc):
    for key, wave in doc.items():
        if not key.startswith('wave'):
            continue
        placement = wave['placement']
        for enemy in (placement['slots'].values() if placement['mode'] == 'fixed'
                      else placement['candidates']):
            yield key, enemy


@pytest.mark.integration
@pytest.mark.parametrize('mode', ['fixed', 'auto'])
def test_drops_are_reproducible_and_preserve_quest_schema(tmp_path, mode):
    sprites(tmp_path, 4, 5, 6, 7)
    make_csv(tmp_path)
    request = configured(mode=mode) if mode == 'auto' else configured()
    first = preview(tmp_path, request)
    assert first['document'] == preview(tmp_path, request)['document']
    assert 3 <= first['drop_entry_count'] <= 4
    assert not [f for f in validate_quest(first['document']) if f.severity == 'error']
    got = []
    for wave, enemy in entries(first['document']):
        assert isinstance(enemy['drop'], dict)
        for item_id, item in enemy['drop'].items():
            got.append((wave, enemy['id'], item_id))
            assert item_id in ('301', '302')
            assert 1 <= item['count'] <= 4
            if item_id == '301':
                assert 0.1234 <= item['probability'] <= 0.3876
            else:
                assert item == {'probability': 1.0, 'count': 2}
    assert len(got) == first['drop_entry_count']
    planned = create(tmp_path, request, first['revision'], first['pool_revision'])
    assert planned['count'] == 2
    saved = parse_json_bytes((tmp_path / planned['created'][0]).read_bytes())
    assert saved == parse_json_bytes(serialize_quest(first['document']))
    assert saved['enemy_status'] == first['document']['enemy_status']


@pytest.mark.integration
@pytest.mark.compatibility
def test_empty_drop_settings_remain_compatible_with_old_requests(tmp_path):
    sprites(tmp_path, 4)
    document = preview(tmp_path, options(wave_count=1, quest_count=1,
                                         min_count=1, max_count=1))['document']
    assert all(not enemy['drop'] for _, enemy in entries(document))


@pytest.mark.integration
@pytest.mark.parametrize('patch', [
    {'drop_count': [0, 2881]},
    {'drop_count': [3, 2]},
    {'drop_count': [1, 1], 'drop_rules': []},
    {'drop_count': [0, 1], 'drop_rules': [DROP_RULES[0], DROP_RULES[0]]},
    {'drop_rules': [{'item_id': 1, 'probability_percent': [0, 100.01], 'count': [1, 2]}]},
    {'drop_rules': [{'item_id': 1, 'probability_percent': [12.345, 50], 'count': [1, 2]}]},
    {'drop_rules': [{'item_id': 1, 'probability_percent': [50, 20], 'count': [1, 2]}]},
    {'drop_rules': [{'item_id': 1, 'probability_percent': [10, 20], 'count': [0, 2]}]},
    {'drop_rules': [{'item_id': 1, 'probability_percent': [10, 20], 'count': [4, 2]}]},
    {'drop_rules': [{'item_id': True, 'probability_percent': [10, 20], 'count': [1, 2]}]},
    {'drop_rules': [{'item_id': 1, 'probability_percent': ['25', 50], 'count': [1, 2]}]},
    {'drop_rules': [{'item_id': 1, 'probability_percent': [10, 20], 'count': [1, 2], 'other': 1}]},
    {'drop_rules': [dict(DROP_RULES[0])] * 33},
    {'item_master_path': '../../outside.csv'},
])
def test_rejects_invalid_drop_settings_without_writing(tmp_path, patch):
    sprites(tmp_path, 1, 2)
    make_csv(tmp_path)
    config = configured()
    config.update(patch)
    with pytest.raises(ValueError):
        preview(tmp_path, config)
    assert not list((tmp_path / 'out/quest').glob('*.json'))


@pytest.mark.integration
def test_impossible_drop_capacity_is_reported(tmp_path):
    sprites(tmp_path, 1)
    make_csv(tmp_path)
    request = configured(wave_count=1, quest_count=1, min_count=1, max_count=1)
    request['drop_rules'] = [DROP_RULES[0]]
    request['drop_count'] = [2, 2]
    with pytest.raises(ValueError, match='不足'):
        preview(tmp_path, request)


def make_csv(root):
    csv_path = root / 'out/data/item/offline_item_master.csv'
    csv_path.parent.mkdir(parents=True, exist_ok=True)
    csv_path.write_text('ID,Name,IconFileName\n301,薬草,\n302,宝石,\n', encoding='utf-8')
    return csv_path


@pytest.mark.integration
def test_master_csv_checks_item_ids_and_stale_preview(tmp_path):
    sprites(tmp_path, 4, 5)
    csv_path = make_csv(tmp_path)
    request = configured(item_master_path='out/data/item/offline_item_master.csv')
    plan = preview(tmp_path, request)
    with pytest.raises(ValueError, match='存在しないItem ID'):
        preview(tmp_path, {**request, 'drop_rules': [
            {'item_id': 999, 'probability_percent': [50, 50], 'count': [1, 1]}]})
    csv_path.write_text('ID,Name,IconFileName\n301,薬草2,\n302,宝石,\n', encoding='utf-8')
    from server.storage import StorageError
    with pytest.raises(StorageError, match='アイテムCSV'):
        create(tmp_path, request, plan['revision'], plan['pool_revision'])
    assert not list((tmp_path / 'out/quest').glob('*.json'))


@pytest.mark.integration
def test_no_master_rejects_unverified_item_id(tmp_path):
    sprites(tmp_path, 4)
    request = options(wave_count=1, quest_count=1, min_count=1, max_count=1,
                      drop_rules=[{'item_id': 900, 'probability_percent': [0, 0], 'count': [1, 1]}],
                      drop_count=[1, 1])
    with pytest.raises(ValueError, match='Offline Item CSV'):
        preview(tmp_path, request)
    path = make_csv(tmp_path)
    path.write_text('ID,Name,IconFileName\n900,素材,\n', encoding='utf-8')
    doc = preview(tmp_path, request)['document']
    assert [enemy['drop'] for _, enemy in entries(doc)] == [{'900': {'probability': 0.0, 'count': 1}}]


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_drop_rules_preview_and_bulk_save(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    sprites(tmp_path, 1, 2, 3)
    make_csv(tmp_path)
    bridge = NativeBridge(tmp_path)
    with playwright.sync_playwright() as play:
        browser = play.chromium.launch(headless=True, executable_path=chromium_path(),
                                       args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width': 1430, 'height': 920})
            errors = []
            page.on('pageerror', lambda error: errors.append(str(error)))
            page.expose_binding('native_request', lambda source, path, data=None: bridge.request(path, data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.locator('[data-route=quest]').click()
            page.locator('[data-action=quest-random]').click()
            page.locator('#random-objecttype').select_option('0')
            page.locator('#random-waves').fill('10')
            page.locator('#random-waves').evaluate('(e)=>{if(e.max!=="10")throw Error("incorrect max")}')
            page.locator('#random-quests').fill('2')
            page.locator('#random-min-count').fill('1')
            page.locator('#random-max-count').fill('2')
            expect(page.locator('#random-master-path option')).to_have_count(2, timeout=10000)
            page.locator('#random-master-path').select_option('out/data/item/offline_item_master.csv')
            expect(page.locator('#random-master-status')).to_contain_text('2件', timeout=10000)
            page.locator('#random-item-search').fill('薬草')
            page.locator('[data-random-item="301"]').click()
            expect(page.locator('[data-drop-rule]')).to_have_count(1)
            page.locator('[data-drop="prob-min"]').fill('12.34')
            page.locator('[data-drop="prob-max"]').fill('12.34')
            page.locator('[data-drop="count-min"]').fill('2')
            page.locator('[data-drop="count-max"]').fill('2')
            page.locator('#random-drop-min').fill('2')
            page.locator('#random-drop-max').fill('2')
            page.locator('[data-reward-search]').fill('薬草')
            page.locator('[data-reward-choice="301"]').click()
            page.locator('[data-reward-count]').fill('7')
            page.locator('[data-action=random-preview]').click()
            expect(page.locator('#random-status')).to_contain_text('Drop候補 2件', timeout=12000)
            expect(page.locator('#random-result')).to_contain_text('12.34')
            page.locator('[data-action=submit]').click()
            expect(page.locator('[data-quest-item]')).to_have_count(2, timeout=12000)
            for index in (1, 2):
                quest = json.loads((tmp_path / f'out/quest/{index}.json').read_text())
                assert len([w for w in quest if w.startswith('wave')]) == 10
                drops = [drop for _, enemy in entries(quest) for drop in enemy['drop'].values()]
                assert quest['clear_rewards'] == [{'item_id':301,'count':7}]
                assert len(drops) == 2
                assert all(drop == {'probability': .1234, 'count': 2} for drop in drops)
            assert not errors, errors
        finally:
            browser.close()
    bridge._close()
