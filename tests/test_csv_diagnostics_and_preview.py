"""API and browser regressions for canonical Formation path, readable CSV errors,
 and right-facing Character ExportJson preview.
"""
from __future__ import annotations

from browser_support import chromium_path

import re
import json
import shutil
from pathlib import Path

import pytest

from server.native_bridge import NativeBridge
from server.native_html import build_html
from server.paths import FORMATION_CSV_PATH
from server.character_master import COLUMNS as CHAR_COLUMNS
from server.extra_masters import COLUMNS as MASTER_COLUMNS


FORMATION_HEADER = 'ID,Name,Description,GridID1,Effect,GridID2,Effect,GridID3,Effect,GridID4,Effect,GridID5,Effect'
FORMATION_RECORD = '1,Test,,1,NONE,2,NONE,3,NONE,4,NONE,5,NONE'


def _error(response):
    assert response['ok'] is False, response
    return str(response.get('detail', response.get('error', response)))




@pytest.mark.integration
@pytest.mark.parametrize('kind', ['skill', 'ability', 'tactics'])
def test_master_header_error_explains_actual_column(kind, tmp_path):
    bridge = NativeBridge(tmp_path)
    try:
        path = f'out/assets/data/{kind}/{kind}_master.csv'
        file = tmp_path / path
        file.parent.mkdir(parents=True, exist_ok=True)
        expected = list(MASTER_COLUMNS[kind])
        wrong = list(expected)
        wrong[3] = 'UnexpectedCode'
        file.write_text(','.join(wrong) + '\n', encoding='utf-8')
        error = _error(bridge.request('/api/master-csv/open', {'kind': kind, 'path': path}))
        assert '1行目' in error and '4列目' in error
        assert expected[3] in error and 'UnexpectedCode' in error
        assert '期待する列順' in error and '実際の列順' in error
    finally:
        bridge._close()


@pytest.mark.integration
def test_character_header_and_row_errors_are_actionable(tmp_path):
    bridge = NativeBridge(tmp_path)
    try:
        path = 'out/assets/data/character/character_master.csv'
        file = tmp_path / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(','.join(CHAR_COLUMNS[:-1]) + '\n', encoding='utf-8')
        error = _error(bridge.request('/api/character-master/open', {'path': path}))
        assert '1行目' in error and '13列' in error and '14列' in error
        assert 'SupportSkill' in error
        file.write_text(','.join(CHAR_COLUMNS) + '\n1,0,0\n', encoding='utf-8')
        error = _error(bridge.request('/api/character-master/open', {'path': path}))
        assert '2行目' in error and '14列' in error and '3列' in error
        assert '不足' in error and 'HP' in error
    finally:
        bridge._close()


@pytest.mark.integration
def test_formation_csv_open_reports_field_and_expected_header(tmp_path):
    bridge = NativeBridge(tmp_path)
    try:
        path = FORMATION_CSV_PATH
        file = tmp_path / path
        bad_header = FORMATION_HEADER.replace('GridID3', 'OtherField')
        file.write_text(bad_header + '\n' + FORMATION_RECORD + '\n', encoding='utf-8')
        original = file.read_bytes()
        error = _error(bridge.request('/api/document/open', {'tool': 'formation', 'path': path}))
        assert '1行目' in error and '8列目' in error and 'GridID3' in error and 'OtherField' in error
        assert file.read_bytes() == original
        file.write_text(FORMATION_HEADER + '\n1,Test,,1,NONE\n', encoding='utf-8')
        error = _error(bridge.request('/api/document/open', {'tool': 'formation', 'path': path}))
        assert '2行目' in error and '13列' in error and '5列' in error
        file.write_text(FORMATION_HEADER + '\n' + FORMATION_RECORD.replace(',3,NONE', ',3,INVALID') + '\n', encoding='utf-8')
        error = _error(bridge.request('/api/document/open', {'tool': 'formation', 'path': path}))
        assert '2行目' in error and 'Effect' in error and 'INVALID' in error
    finally:
        bridge._close()


@pytest.mark.integration
def test_character_preview_reports_invalid_collection_without_fallback(tmp_path):
    bridge = NativeBridge(tmp_path)
    try:
        folder = tmp_path / 'assets/image/character/sprite'
        folder.mkdir(parents=True)
        fixture = Path(__file__).parent / 'fixtures/motion'
        (folder / 'mini_1017_r.ExportJson').write_bytes((fixture / 'synthetic.ExportJson').read_bytes())
        collection = tmp_path / 'assets/memorial/json/collection/1017.json'
        collection.parent.mkdir(parents=True)
        for record in ({}, [], {'charaNo': None}, {'charaNo': True},
                       {'charaNo': -1}, {'charaNo': 1.5}, {'charaNo': ''},
                       {'charaNo': '../17'}, {'charaNo': '１２'}, {'charaNo': '1' * 256}):
            collection.write_text(json.dumps(record), encoding='utf-8')
            response = bridge.request('/api/character-master/preview', {'id': 11017})
            assert response['ok'], response
            result = response['data']
            assert result['kind'] == 'missing', record
            assert result['path'] == collection.relative_to(tmp_path).as_posix()
            assert 'charaNoが未設定または不正' in result['message']
        collection.write_text('{invalid', encoding='utf-8')
        response = bridge.request('/api/character-master/preview', {'id': 11017})
        assert response['ok'] and response['data']['kind'] == 'missing'
        assert 'collection JSONを読み込めません' in response['data']['message']
    finally:
        bridge._close()


@pytest.mark.browser
def test_browser_csv_error_is_persistent_and_readable(tmp_path):
    chromium = chromium_path()
    if not chromium:
        pytest.skip('Chromium is unavailable')
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    path = 'out/assets/data/character/character_master.csv'
    file = tmp_path / path
    file.parent.mkdir(parents=True)
    file.write_text(','.join(CHAR_COLUMNS[:-1]) + '\n', encoding='utf-8')
    bridge = NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as api:
            browser = api.chromium.launch(headless=True, executable_path=chromium, args=['--no-sandbox'])
            try:
                page = browser.new_page()
                page.expose_binding('native_request', lambda source, endpoint, data=None: bridge.request(endpoint, data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(), wait_until='domcontentloaded')
                page.locator('[data-route=character]').click()
                page.locator('#character-master-path').fill(path)
                page.locator('[data-action=character-open]').click()
                dialog = page.locator('#modal-host .dialog')
                expect(dialog).to_be_visible()
                expect(dialog).to_contain_text('SupportSkill')
                expect(dialog).to_contain_text('14列')
                page.wait_for_timeout(6500)
                expect(dialog).to_be_visible()  # longer than the previous transient toast
                dialog.get_by_role('button', name='閉じる').click()
                expect(dialog).to_have_count(0)
            finally:
                browser.close()
    finally:
        bridge._close()


@pytest.mark.browser
def test_browser_character_exportjson_preview_renders_image(tmp_path):
    chromium = chromium_path()
    if not chromium:
        pytest.skip('Chromium is unavailable')
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    folder = tmp_path / 'assets/image/character/sprite'
    folder.mkdir(parents=True)
    fixture = Path(__file__).parent / 'fixtures/motion'
    for name in ('synthetic.plist', 'synthetic.png'):
        (folder / name).write_bytes((fixture / name).read_bytes())
    (folder / 'mini_891_r.ExportJson').write_bytes((fixture / 'synthetic.ExportJson').read_bytes())
    collection = tmp_path / 'assets/memorial/json/collection/1017.json'
    collection.parent.mkdir(parents=True)
    collection.write_text(json.dumps({'charaNo': 891}), encoding='utf-8')
    file = tmp_path / 'out/assets/data/character/character_master.csv'
    file.parent.mkdir(parents=True)
    file.write_text(','.join(CHAR_COLUMNS) + '\n11017,0,1,100,20,10,13,1,0,0,0,0,0,0\n', encoding='utf-8')
    bridge = NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as api:
            browser = api.chromium.launch(headless=True, executable_path=chromium, args=['--no-sandbox'])
            try:
                page = browser.new_page()
                page.expose_binding('native_request', lambda source, endpoint, data=None: bridge.request(endpoint, data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(), wait_until='domcontentloaded')
                page.locator('[data-route=character]').click()
                page.locator('#character-master-path').fill('out/assets/data/character/character_master.csv')
                page.locator('[data-action=character-open]').click()
                expect(page.locator('#character-master-preview')).to_contain_text('mini_891_r.ExportJson')
                expect(page.locator('#character-master-preview')).to_contain_text('CharacterID: 11017 / charaNo: 891')
                image = page.locator('#character-preview-image')
                expect(image).to_have_attribute('src', re.compile(r'^data:image/png;base64,'))
                page.wait_for_function('() => {const img=document.querySelector("#character-preview-image");return img&&img.naturalWidth>0;}')
            finally:
                browser.close()
    finally:
        bridge._close()
