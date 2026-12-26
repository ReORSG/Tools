"""Regression contract for the supplied offline gacha JSON and Character Master CSV."""
from __future__ import annotations

from browser_support import chromium_path

import json
import shutil
from pathlib import Path

import pytest

from server.gacha_tables import (
    CSV_COLUMNS, NORMAL_WEIGHTS, RARE_TENTH_WEIGHTS, load_master,
    master_files, read_table, save_table, validate_table,
)
from server.native_bridge import NativeBridge
from server.native_html import build_html


def make_master(root: Path, *, filename='out/assets/data/character/character_master.csv', ids=None) -> str:
    ids = ids or [1001, 1002, 2001, 2002, 3001, 4001, 4002]
    target = root / filename
    target.parent.mkdir(parents=True, exist_ok=True)
    rows = [','.join(CSV_COLUMNS)]
    for index, identifier in enumerate(ids):
        rows.append(','.join(str(v) for v in (
            identifier, index % 4, 10, 100, 15, 10, index % 33, 1, 0, 0, 0, 0, 0, 0)))
    target.write_text('\n'.join(rows) + '\n', encoding='utf-8')
    return filename


def table():
    return {'R': [1002, 1001], 'SR': [2002, 2001], 'SSR': [3001], 'UR': [4002, 4001]}


def request(master, *, kind='rare', original=None, data=None):
    return {'kind': kind, 'id': 0, 'table': data or table(),
            'master_path': master['path'], 'master_sha256': master['sha256'],
            'expected_sha256': original}


@pytest.mark.integration
def test_master_list_and_real_csv_read_without_rarity_assumption(tmp_path):
    path = make_master(tmp_path)
    discovered = master_files(tmp_path)['files']
    assert any(x['path'] == path for x in discovered)
    result = load_master(tmp_path, path)
    assert result['count'] == 7
    assert result['ids'] == [1001, 1002, 2001, 2002, 3001, 4001, 4002]
    assert len(result['sha256']) == 64
    assert 'rarity' not in result


@pytest.mark.integration
def test_character_display_names_from_fixed_collection_files_are_optional(tmp_path):
    from server.gacha_tables import display_names
    folder = tmp_path / 'assets/memorial/json/collection'
    folder.mkdir(parents=True)
    (folder / 'CUT.json').write_text(json.dumps({'unitList': [{'charaName': '表示名A'}, {'charaName': '<悪意の入力>'}]}), encoding='utf-8')
    (folder / '1001.json').write_text(json.dumps({'charaNo':1001}), encoding='utf-8-sig')
    (folder / '1002.json').write_text(json.dumps({'charaNo':1002}), encoding='utf-8')
    assert display_names(tmp_path, [1001, 1002, 2001, 1000, 5001, 11001, 21001, 1311001, 31001]) == {
        '1001': '表示名A', '1002': '<悪意の入力>', '11001':'表示名A', '21001':'表示名A', '1311001':'表示名A'}
    variants = {'R':[1001], 'SR':[11001], 'SSR':[21001], 'UR':[1311001]}
    assert validate_table(variants,{1001,11001,21001,1311001})['total']==4
    for bad in (1, 31001, 10000000):
        with pytest.raises(ValueError, match='CharacterID'):
            validate_table(dict(variants,R=[bad]),{bad,11001,21001,1311001})
    # The display-only name is never serialized into distribution JSON.
    master = load_master(tmp_path, make_master(tmp_path))
    result = save_table(tmp_path, request(master))
    assert '表示名' not in (tmp_path / result['path']).read_text(encoding='utf-8')


@pytest.mark.unit
def test_validation_rates_and_uniform_candidate_probabilities():
    summary = validate_table(table(), set(table()['R']+table()['SR']+table()['SSR']+table()['UR']))
    assert summary['total'] == 7
    assert summary['normal_weights'] == NORMAL_WEIGHTS == {'R': 81, 'SR': 13, 'SSR': 4, 'UR': 2}
    assert summary['rare_tenth_weights'] == RARE_TENTH_WEIGHTS == {'R': 0, 'SR': 88, 'SSR': 8, 'UR': 4}
    assert summary['rarities']['R']['normal_percent_per_character'] == 40.5
    assert summary['rarities']['SR']['rare_tenth_percent_per_character'] == 44.0
    assert summary['rarities']['SSR']['normal_percent_per_character'] == 4
    assert summary['rarities']['R']['rare_tenth_percent_per_character'] == 0


@pytest.mark.unit
@pytest.mark.parametrize('mutate,detail', [
    (lambda t: t['R'].append(1001), '重複'),
    (lambda t: t['UR'].append(1001), '重複'),
    (lambda t: t['R'].append(9999), '存在しません'),
    (lambda t: t['SSR'].clear(), '1件以上'),
    (lambda t: t.update({'UNKNOWN': [1]}), '4キー'),
    (lambda t: t.update(R=['1001']), '整数'),
    (lambda t: t.update(R=[True]), '整数'),
    (lambda t: t.update(R=[2**32-1]), '整数'),
])
def test_rejects_invalid_candidates(mutate, detail):
    raw = table()
    mutate(raw)
    with pytest.raises(ValueError, match=detail):
        validate_table(raw, {1001, 1002, 2001, 2002, 3001, 4001, 4002})


@pytest.mark.integration
def test_first_open_does_not_generate_production_tables(tmp_path):
    service = NativeBridge(tmp_path)
    try:
        result = service.request('/api/gacha/open', {'kind': 'rare', 'id': 0})
        assert result['ok'] and result['data']['table'] == {r: [] for r in ('R', 'SR', 'SSR', 'UR')}
        assert not list((tmp_path / 'assets/gacha').glob('*.json'))
        invalid = service.request('/api/gacha/open', {'kind': 'rare', 'id': 1})
        assert not invalid['ok']
        assert not list((tmp_path / 'assets/gacha').glob('*.json'))
    finally:
        service._close()


@pytest.mark.integration
def test_saved_json_is_exact_spec_without_weights_or_extra_fields(tmp_path):
    path = make_master(tmp_path)
    master = load_master(tmp_path, path)
    result = save_table(tmp_path, request(master))
    assert result['path'] == 'assets/gacha/gacha_rare_0.json'
    raw = (tmp_path / result['path']).read_bytes()
    obj = json.loads(raw)
    raw_json = raw
    assert raw_json == json.dumps(json.loads(raw_json), ensure_ascii=False, separators=(',', ':')).encode('utf-8')
    assert list(obj) == ['R', 'SR', 'SSR', 'UR']
    assert obj == table()   # candidate order must be preserved, no sort/shuffle.
    assert 'probability' not in raw.decode('utf-8')
    assert read_table(tmp_path, 'rare', 0)['sha256'] == result['sha256']
    second = save_table(tmp_path, request(master, kind='normal'))
    assert second['path'] == 'assets/gacha/gacha_normal_0.json'
    assert json.loads((tmp_path / second['path']).read_text(encoding='utf-8')) == table()


@pytest.mark.integration
def test_edit_creates_backup_and_detects_external_conflict(tmp_path):
    master = load_master(tmp_path, make_master(tmp_path))
    first = save_table(tmp_path, request(master))
    altered = table()
    altered['R'] = list(reversed(altered['R']))
    update = save_table(tmp_path, request(master, original=first['sha256'], data=altered))
    assert update['backup'] is None
    assert json.loads((tmp_path / first['path']).read_text(encoding='utf-8')) == altered
    with pytest.raises(ValueError, match='外部で変更された|上書き'):
        save_table(tmp_path, request(master, original=first['sha256']))
    with pytest.raises(ValueError, match='上書き'):
        save_table(tmp_path, request(master, original=None))
    assert json.loads((tmp_path / first['path']).read_text(encoding='utf-8')) == altered


@pytest.mark.integration
def test_csv_change_after_loading_refuses_save(tmp_path):
    path = make_master(tmp_path)
    master = load_master(tmp_path, path)
    (tmp_path / path).write_text((tmp_path / path).read_text(encoding='utf-8').replace('1001,', '1111,'), encoding='utf-8')
    with pytest.raises(ValueError, match='更新されています'):
        save_table(tmp_path, request(master))
    assert not (tmp_path / 'assets/gacha/gacha_rare_0.json').exists()


@pytest.mark.integration
@pytest.mark.parametrize('text,detail', [
    ('ID,Rarity\n1001,R\n', '14列'),
    (','.join(CSV_COLUMNS) + '\n1001,0,0,100,10,10,0,0,0,0,0,0,0,0\n1001,0,0,100,10,10,0,0,0,0,0,0,0,0\n', '重複'),
    (','.join(CSV_COLUMNS) + '\n1001,0,0,100,10,10,33,0,0,0,0,0,0,0\n', 'Speed'),
    (','.join(CSV_COLUMNS) + '\n1001,0,0,100,10,10,x,0,0,0,0,0,0,0\n', '整数'),
])
def test_invalid_character_master_is_rejected(tmp_path, text, detail):
    path = 'out/assets/data/character/character.csv'
    target = tmp_path / path
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(text, encoding='utf-8')
    with pytest.raises(ValueError, match=detail):
        load_master(tmp_path, path)


@pytest.mark.integration
def test_reject_csv_path_escape_and_symlink(tmp_path):
    with pytest.raises(ValueError):
        load_master(tmp_path, '../../external.csv')
    external = tmp_path / 'master.csv'
    external.write_text(','.join(CSV_COLUMNS)+'\n',encoding='utf-8')
    folder = tmp_path / 'out/assets/data/character'
    folder.mkdir(parents=True)
    (folder / 'evil.csv').symlink_to(external)
    with pytest.raises(ValueError):
        load_master(tmp_path, 'out/assets/data/character/evil.csv')


@pytest.mark.integration
def test_native_bridge_validation_and_bad_json_duplicate_keys(tmp_path):
    path = make_master(tmp_path)
    service = NativeBridge(tmp_path)
    try:
        master = service.request('/api/gacha/master', {'path': path})
        assert master['ok']
        result = service.request('/api/gacha/save', request(master['data']))
        assert result['ok'], result
        duplicated = (tmp_path/'assets/gacha/gacha_rare_0.json')
        duplicated.write_text('{"R": [1001], "R": [1002], "SR": [], "SSR": [], "UR": []}', encoding='utf-8')
        failure = service.request('/api/gacha/open', {'kind':'rare','id':0})
        assert not failure['ok'] and '重複' in failure['detail']
    finally:
        service._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_gacha_candidate_edit_validation_and_save(tmp_path):
    sync = pytest.importorskip('playwright.sync_api')
    make_master(tmp_path)
    collection = tmp_path / "assets/memorial/json/collection"
    collection.mkdir(parents=True)
    (collection / "CUT.json").write_text(json.dumps({"unitList": [{"charaName": "検索対象A"}, {"charaName": "検索対象B"}]}), encoding="utf-8")
    (collection / "1001.json").write_text(json.dumps({"charaNo":1001}), encoding="utf-8")
    (collection / "1002.json").write_text(json.dumps({"charaNo":1002}), encoding="utf-8")
    service = NativeBridge(tmp_path)
    with sync.sync_playwright() as play:
        browser = play.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width':1400,'height':880})
            errors = []
            page.on('pageerror', lambda error: errors.append(str(error)))
            page.expose_binding('native_request', lambda source,path,data=None: service.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.locator('[data-route=gacha]').click()
            page.get_by_text('Character Master 7件を読み込',exact=False).count()  # may auto-load without toast.
            page.locator('#gacha-master-state').get_by_text('読み込み済み',exact=False).wait_for(timeout=9000)
            # Select by display name, then by ID. Selection order is JSON order.
            page.locator('[data-action=gacha-picker][data-rarity=R]').click()
            page.locator('#gacha-picker-search').fill('検索対象B')
            page.locator('[data-picker-id="1002"]').check()
            page.locator('#gacha-picker-search').fill('1001')
            page.locator('[data-picker-id="1001"]').check()
            assert page.locator('#gacha-picker-count').inner_text() == '2件選択中'
            page.locator('[data-action=submit]').click()
            page.locator('[data-action=gacha-picker][data-rarity=SR]').click()
            page.locator('#gacha-picker-unused').uncheck()
            assert page.locator('[data-picker-id="1001"]').is_disabled()
            page.locator('[data-action=cancel]').click()
            page.locator('#gacha-filter').fill('検索対象B')
            assert page.locator('#gacha-rows-R tr').count() == 1
            page.locator('#gacha-filter').fill('')
            for rarity, identifiers in [('SR','2002 2001'),('SSR','3001'),('UR','4002\n4001')]:
                page.locator(f'#gacha-add-{rarity}').fill(identifiers)
                page.locator(f'[data-action=gacha-add][data-rarity={rarity}]').click()
            assert page.locator('#gacha-count-R').inner_text().startswith('2件')
            page.locator('[data-action=gacha-validate]').click()
            page.get_by_text('検証成功: 合計7件').wait_for(timeout=9000)
            page.once('dialog', lambda dialog: dialog.accept())
            page.locator('[data-action=gacha-save]').click()
            page.get_by_text('保存しました: assets/gacha/gacha_rare_0.json',exact=False).wait_for(timeout=9000)
            assert json.loads((tmp_path/'assets/gacha/gacha_rare_0.json').read_text(encoding='utf-8')) == table()
            # Switching tables must not overwrite the other currency's table.
            page.locator('#gacha-kind').select_option('normal')
            page.locator('#gacha-count-R').get_by_text('0件',exact=False).wait_for(timeout=9000)
            for rarity, identifiers in [('R','1001 1002'),('SR','2001 2002'),('SSR','3001'),('UR','4001 4002')]:
                page.locator(f'#gacha-add-{rarity}').fill(identifiers)
                page.locator(f'[data-action=gacha-add][data-rarity={rarity}]').click()
            page.locator('[data-action=gacha-validate]').click()
            page.get_by_text('検証成功: 合計7件').wait_for(timeout=9000)
            page.once('dialog', lambda dialog: dialog.accept())
            page.locator('[data-action=gacha-save]').click()
            page.get_by_text('保存しました: assets/gacha/gacha_normal_0.json',exact=False).wait_for(timeout=9000)
            assert json.loads((tmp_path/'assets/gacha/gacha_normal_0.json').read_text(encoding='utf-8'))['R'] == [1001,1002]
            page.locator('#gacha-kind').select_option('rare')
            page.locator('#gacha-count-R').get_by_text('2件',exact=False).wait_for(timeout=9000)
            assert page.locator('#gacha-rows-R tr').first.locator('td').nth(1).inner_text().splitlines()[0] == '1002'
            assert not errors, errors
        finally:
            browser.close()
    service._close()
