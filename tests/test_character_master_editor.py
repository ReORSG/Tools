"""Character Master source CSV editing and atlas preview acceptance tests."""
from __future__ import annotations

from browser_support import chromium_path

import csv
import io
import json
import shutil
from pathlib import Path

import pytest

from server.character_master import COLUMNS, csv_bytes, parse_csv, validate_rows
from server.native_bridge import NativeBridge
from server.native_html import build_html


@pytest.fixture
def app(tmp_path: Path):
    (tmp_path/'out/assets/data/character').mkdir(parents=True)
    (tmp_path/'out/assets/data/skill').mkdir(parents=True)
    (tmp_path/'out/assets/data/skill/skill_master.csv').write_text(
        'ID,Name,Description,MainEffect,SubEffect,MainEffectLevel,SubEffectLevel,ProbabilityLevel\n'
        '11,,,ENEMY_ONE_ATTACK,,1,,\n12,,,H_LINE,,0,,\n', encoding='utf-8')
    (tmp_path/'out/assets/data/tactics').mkdir(parents=True)
    (tmp_path/'out/assets/data/tactics/tactics_master.csv').write_text('ID,Name,Description,TP,Target,LimitType,Limit,Effect,EffectLevel,Talent\n99,,,5,SELF,,0,BLOCK_SURPRISE,0,0\n22,,,5,SELF,,0,BLOCK_SURPRISE,0,0\n', encoding='utf-8')
    original = [1001, 0, 9, 120, 200, 30, 0, 11, 12, 0, 0, 7, 8, 9]
    (tmp_path/'out/assets/data/character/char.csv').write_bytes(csv_bytes([original]))
    instance = NativeBridge(tmp_path)
    yield instance, tmp_path, original
    instance._close()


def _unwrap(response):
    assert response['ok'], response
    return response['data']


@pytest.mark.unit
def test_csv_format_round_trip_with_exact_14_integer_columns(app):
    bridge, root, original = app
    doc = _unwrap(bridge.request('/api/character-master/open', {'path':'out/assets/data/character/char.csv'}))
    assert doc['rows'] == [original]
    assert tuple(doc['columns']) == COLUMNS
    modified = [list(original)]
    modified[0][1] = 3
    modified[0][6] = 32
    modified[0][9] = 99
    modified[0][10] = 22
    modified[0][11:] = [17, 18, 19]
    result = _unwrap(bridge.request('/api/character-master/save', {
        'path':'out/assets/data/character/char.csv','rows':modified,'expected_sha256':doc['sha256']}))
    assert result['backup'] is None
    assert _unwrap(bridge.request('/api/character-master/open',{'path':'out/assets/data/character/char.csv'}))['rows']==modified
    saved = (root/'out/assets/data/character/char.csv').read_text(encoding='utf-8').splitlines()
    assert saved[0] == ','.join(COLUMNS)
    assert len(next(csv.reader([saved[1]]))) == 14


@pytest.mark.unit
@pytest.mark.parametrize('column,wrong', [
    (0, 4294967295), (1, 4), (2, 100), (3, -1), (4, 65536),
    (5, 65536), (6, 33), (7, 4294967295), (8, -1), (11, 'x'), (12, 1.25),
])
def test_invalid_numbers_rejected_without_touching_csv(app, column, wrong):
    bridge, root, original = app
    old = (root/'out/assets/data/character/char.csv').read_bytes()
    document = _unwrap(bridge.request('/api/character-master/open', {'path':'out/assets/data/character/char.csv'}))
    row = list(original)
    row[column] = wrong
    response = bridge.request('/api/character-master/save', {'path':'out/assets/data/character/char.csv',
        'rows':[row], 'expected_sha256':document['sha256']})
    assert not response['ok']
    assert (root/'out/assets/data/character/char.csv').read_bytes() == old


@pytest.mark.unit
def test_duplicate_or_missing_skill_ref_rejected(app):
    bridge, root, original = app
    doc = _unwrap(bridge.request('/api/character-master/open', {'path':'out/assets/data/character/char.csv'}))
    for rows in ([original, original], [[*original[:7], 13, 0, *original[9:]]],
                 [[*original[:7], original[7], original[7], *original[9:]]]):
        outcome = bridge.request('/api/character-master/save', {
            'path':'out/assets/data/character/char.csv','rows':rows,'expected_sha256':doc['sha256']})
        assert not outcome['ok']
    assert validate_rows([[*original[:7], 0, 0, *original[9:]]])[0][7:9] == [0, 0]
    (root/'out/assets/data/skill/skill_master.csv').unlink()
    assert not bridge.request('/api/character-master/save', {
        'path':'out/assets/data/character/char.csv','rows':[original],'expected_sha256':doc['sha256']})['ok']


@pytest.mark.unit
def test_stale_save_conflict_preserves_external_edit(app):
    bridge, root, original = app
    doc = _unwrap(bridge.request('/api/character-master/open', {'path':'out/assets/data/character/char.csv'}))
    target = root/'out/assets/data/character/char.csv'
    target.write_bytes(csv_bytes([[*original[:3], 500, *original[4:]]]))
    after = target.read_bytes()
    attempt = bridge.request('/api/character-master/save', {
        'path':'out/assets/data/character/char.csv','rows':[original],'expected_sha256':doc['sha256']})
    assert not attempt['ok']
    assert target.read_bytes()==after


@pytest.mark.unit
def test_new_csv_and_bad_paths(app):
    bridge, root, original = app
    created = _unwrap(bridge.request('/api/character-master/save', {
        'path':'out/assets/data/character/new_characters.csv','rows':[original], 'expected_sha256':None}))
    assert created['path']=='out/assets/data/character/new_characters.csv'
    assert not bridge.request('/api/character-master/save', {
        'path':'out/assets/data/character/new_characters.csv','rows':[original],'expected_sha256':None})['ok']
    for value in ('../escape.csv','out/../other.csv','assets/malformed.json','/tmp/a.csv'):
        assert not bridge.request('/api/character-master/save', {
            'path':value,'rows':[original],'expected_sha256':None})['ok']


@pytest.mark.unit
def test_character_name_is_display_only(app):
    bridge, root, original = app
    path=root/'assets/memorial/json/collection/1001.json'
    path.parent.mkdir(parents=True)
    path.write_text('{"name":"テスト騎士"}',encoding='utf-8')
    doc = _unwrap(bridge.request('/api/character-master/open',{'path':'out/assets/data/character/char.csv'}))
    assert doc['names']['1001']=='テスト騎士'
    assert doc['rows']==[original]
    for ident,bp in ((1,9),(30001,9),(1311234,9),(10000000,1)):
        invalid=[ident,original[1],bp,*original[3:]]
        with pytest.raises(ValueError):validate_rows([invalid])
    for ident,bp in ((1000,9),(1311234,13),(9929999,99),(11001,9),(21001,9)):
        valid=[ident,original[1],bp,*original[3:]]
        assert validate_rows([valid])==[valid]
    assert tuple(COLUMNS)==('ID','Attribute','BP','HP','Attack','Defence','Speed',
       'Skill','UF','Tactics1','Tactics2','Characteristic','KnightSkill','SupportSkill')


@pytest.mark.integration
def test_character_preview_uses_collection_chara_no_and_right_facing_exportjson(app):
    bridge, root, _ = app
    assets = root / 'assets/image/character/sprite'
    assets.mkdir(parents=True)
    collection = root / 'assets/memorial/json/collection/1001.json'
    collection.parent.mkdir(parents=True)
    fixture = Path(__file__).parent / 'fixtures/motion'
    # Direct CharacterID and left-facing assets are not valid substitutes.
    for name in ('mini_1001_r.ExportJson', 'mini_765_l.ExportJson'):
        (assets / name).write_bytes((fixture / 'synthetic.ExportJson').read_bytes())
    (assets / 'mini_765_l.plist').write_bytes((fixture / 'synthetic.plist').read_bytes())
    missing = _unwrap(bridge.request('/api/character-master/preview', {'id': 1001}))
    assert missing['kind'] == 'missing'
    assert missing['path'] == collection.relative_to(root).as_posix()
    assert 'collection JSONがありません' in missing['message']
    collection.write_text(json.dumps({'charaNo': 765}), encoding='utf-8')
    missing = _unwrap(bridge.request('/api/character-master/preview', {'id': 1001}))
    assert missing['kind'] == 'missing'
    assert missing['path'] == 'assets/image/character/sprite/mini_765_r.ExportJson'
    for name in ('mini_765_r.ExportJson', 'mini_0765_r.ExportJson'):
        (assets / name).write_bytes((fixture / 'synthetic.ExportJson').read_bytes())
    (assets / 'synthetic.plist').write_bytes((fixture / 'synthetic.plist').read_bytes())
    (assets / 'synthetic.png').write_bytes((fixture / 'synthetic.png').read_bytes())
    for value, token in [(765, '765'), ('0765', '0765')]:
        collection.write_text(json.dumps({'charaNo': value}), encoding='utf-8-sig')
        result = _unwrap(bridge.request('/api/character-master/preview', {'id': 11001}))
        assert result['kind'] == 'motion'
        assert result['path'] == f'assets/image/character/sprite/mini_{token}_r.ExportJson'
        assert result['charaNo'] == token
        assert 'SyntheticActor' in result['armatures']


@pytest.mark.browser
def test_browser_character_edit_and_save(app):
    if not chromium_path():
        pytest.skip('Chromium is unavailable')
    playwright=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    bridge, root, original=app
    with playwright.sync_playwright() as playwright_api:
        browser=playwright_api.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1380,'height':940})
            errors=[]
            page.on('pageerror',lambda error:errors.append(str(error)))
            page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
            page.evaluate('window.pywebview={api:{request:(path,data)=>window.native_request(path,data)}}')
            page.on('dialog',lambda dialog:dialog.accept())
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=character]').click()
            page.locator('#character-master-path').fill('out/assets/data/character/char.csv')
            page.locator('[data-action=character-open]').click()
            expect(page.locator('#character-master-records .character-row')).to_have_count(1)
            expect(page.locator('[data-character-field="6"]')).to_have_value('0')
            speed_options = page.locator('[data-character-field="6"] option')
            expected = ['SS9', 'SS8', 'SS7', 'SS6', 'SS5', 'SS4', 'SS3', 'SS2', 'SS1', 'SS+', 'SS', 'SS-', 'S+', 'S', 'S-', 'A+', 'A', 'A-', 'B+', 'B', 'B-', 'C+', 'C', 'C-', 'D+', 'D', 'D-', 'E+', 'E', 'E-', 'F+', 'F', 'F-']
            assert speed_options.all_text_contents() == [f'{name} ({i})' for i, name in enumerate(expected)]
            page.locator('[data-character-field="1"]').select_option('3')
            page.locator('[data-character-field="6"]').select_option('32')
            page.locator('[data-character-field="3"]').fill('550')
            page.locator('[data-action=character-save]').click()
            expect(page.locator('#character-master-status')).to_contain_text('保存済み')
            assert parse_csv((root/'out/assets/data/character/char.csv').read_bytes())[0][1:7]==[3,9,550,200,30,32]
            page.locator('.character-id-builder summary').click()
            page.locator('#character-id-variant').fill('13')
            page.locator('#character-id-flag').select_option('1')
            page.locator('#character-id-base').fill('1234')
            page.locator('#character-id-apply').click()
            expect(page.locator('[data-character-field="0"]')).to_have_value('1311234')
            expect(page.locator('[data-character-field="2"]')).to_have_value('13')
            page.locator('[data-action=character-save]').click()
            expect(page.locator('#character-master-status')).to_contain_text('保存済み')
            assert parse_csv((root/'out/assets/data/character/char.csv').read_bytes())[0][:3]==[1311234,3,13]
            assert not errors, errors
        finally:
            browser.close()


@pytest.mark.unit
def test_malformed_rows_can_be_loaded_and_corrected(app):
    bridge, root, original = app
    source=root/'out/assets/data/character/char.csv'
    source.write_text(','.join(COLUMNS)+'\n'+','.join(map(str, [1001, '不正', *original[2:]]))+'\n', encoding='utf-8')
    doc=_unwrap(bridge.request('/api/character-master/open', {'path':'out/assets/data/character/char.csv'}))
    assert doc['rows'][0][1]=='不正'
    assert doc['issues']
    assert not bridge.request('/api/character-master/save', {
        'path':'out/assets/data/character/char.csv','rows':doc['rows'],'expected_sha256':doc['sha256']})['ok']
    doc['rows'][0][1]=2
    assert _unwrap(bridge.request('/api/character-master/save', {
        'path':'out/assets/data/character/char.csv','rows':doc['rows'],'expected_sha256':doc['sha256']}))['sha256']
    assert parse_csv(source.read_bytes())[0][1] == 2


@pytest.mark.unit
def test_utf8_bom_and_cp932_input_are_supported(app):
    _, _, original=app
    data=csv_bytes([original])
    assert parse_csv(b'\xef\xbb\xbf'+data)==[original]
    assert parse_csv(data.decode().encode('cp932'))==[original]


@pytest.mark.unit
def test_missing_asset_does_not_affect_csv_save(app):
    bridge, root, original=app
    assert _unwrap(bridge.request('/api/character-master/preview', {'id':1001}))['kind']=='missing'
    doc=_unwrap(bridge.request('/api/character-master/open', {'path':'out/assets/data/character/char.csv'}))
    assert _unwrap(bridge.request('/api/character-master/save', {
        'path':'out/assets/data/character/char.csv','rows':doc['rows'],'expected_sha256':doc['sha256']}))['sha256']
