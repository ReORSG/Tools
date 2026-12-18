"""Formation writes to out/data/formation; prior location remains import-only."""
from __future__ import annotations

import pytest
from browser_support import chromium_path

from server.native_bridge import NativeBridge
from server.paths import FORMATION_CSV_PATH, LEGACY_FORMATION_CSV_PATH

CSV = ("ID,Name,Description,GridID1,Effect,GridID2,Effect,GridID3,Effect,GridID4,Effect,GridID5,Effect\n"
       "1,先頭,,1,NONE,2,NONE,3,NONE,4,NONE,5,NONE\n")


@pytest.mark.integration
@pytest.mark.compatibility
def test_formation_has_exact_read_write_path_and_no_old_file_migration(tmp_path):
    bridge = NativeBridge(tmp_path)
    try:
        assert (tmp_path / 'out/data/formation').is_dir()
        old = tmp_path / 'out/formations.csv'
        old.write_text('untouched', encoding='utf-8')
        former = tmp_path / 'assets/formation/formation.csv'
        former.parent.mkdir(exist_ok=True)
        former.write_text('old path is not imported', encoding='utf-8')
        assert bridge.request('/api/files?kind=formation')['data']['files'] == []
        legacy = tmp_path / LEGACY_FORMATION_CSV_PATH
        legacy.parent.mkdir(parents=True, exist_ok=True)
        legacy.write_text(CSV, encoding='utf-8')
        assert [f['path'] for f in bridge.request('/api/files?kind=formation')['data']['files']] == [LEGACY_FORMATION_CSV_PATH]
        opened = bridge.request('/api/document/open', {'tool':'formation','path':LEGACY_FORMATION_CSV_PATH})
        assert opened['ok'] and '先頭' in opened['data']['csv']
        assert not bridge.request('/api/document/save', {'tool':'formation','path':LEGACY_FORMATION_CSV_PATH,'csv':CSV})['ok']
        for path in ('out/formations.csv', 'assets/formation/formation.csv',
                     'assets/other.csv', 'out/assets/formation/other.csv',
                     'out/assets/formation/sub/formation.csv'):
            assert bridge.request('/api/document/save', {
                'tool': 'formation', 'path': path, 'csv': CSV,
            })['ok'] is False
            assert bridge.request('/api/document/open', {
                'tool': 'formation', 'path': path,
            })['ok'] is False
        result = bridge.request('/api/document/save', {
            'tool': 'formation', 'path': FORMATION_CSV_PATH, 'csv': CSV,
        })
        assert result['ok'], result
        target = tmp_path / FORMATION_CSV_PATH
        assert target.read_bytes().startswith(b'\xef\xbb\xbf')
        assert old.read_text(encoding='utf-8') == 'untouched'
        assert former.read_text(encoding='utf-8') == 'old path is not imported'
        files = bridge.request('/api/files?kind=formation')['data']['files']
        assert [item['path'] for item in files] == [FORMATION_CSV_PATH, LEGACY_FORMATION_CSV_PATH]
        # Additional CSV files are never offered as formation projects.
        (tmp_path / 'out/assets/formation/other.csv').write_text('other', encoding='utf-8')
        assert [item['path'] for item in bridge.request('/api/files?kind=formation')['data']['files']] == [FORMATION_CSV_PATH, LEGACY_FORMATION_CSV_PATH]
    finally:
        bridge._close()


@pytest.mark.integration
def test_formation_backup_and_concurrent_edit_detection(tmp_path):
    bridge = NativeBridge(tmp_path)
    try:
        first = bridge.request('/api/document/save', {
            'tool': 'formation', 'path': FORMATION_CSV_PATH, 'csv': CSV,
        })
        assert first['ok'], first
        prior_sha = first['data']['sha256']
        changed = CSV.replace('先頭', '更新済')
        response = bridge.request('/api/document/save', {
            'tool': 'formation', 'path': FORMATION_CSV_PATH, 'csv': changed,
            'expected_sha256': prior_sha, 'overwrite': True,
        })
        assert response['ok'], response
        backup = tmp_path / response['data']['backup']
        assert backup.is_file()
        assert b'\xef\xbb\xbf' in backup.read_bytes()
        refused = bridge.request('/api/document/save', {
            'tool': 'formation', 'path': FORMATION_CSV_PATH, 'csv': CSV,
            'expected_sha256': prior_sha, 'overwrite': True,
        })
        assert refused['ok'] is False
        assert '更新済' in (tmp_path / FORMATION_CSV_PATH).read_text(encoding='utf-8-sig')
    finally:
        bridge._close()


# Browser-level attribute/Undo/Redo contract.
import shutil
from server.native_html import build_html
CHROMIUM = chromium_path()

@pytest.mark.browser
@pytest.mark.skipif(not CHROMIUM, reason='Chromiumがありません')
def test_board_attribute_labels_update_for_edit_undo_and_redo(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    native = NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as play:
            browser = play.chromium.launch(headless=True, executable_path=CHROMIUM, args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width': 1450, 'height': 900})
                errors, requests = [], []
                page.on('pageerror', lambda exc: errors.append(str(exc)))
                page.on('request', lambda req: requests.append(req.url))
                page.expose_binding('native_request', lambda source, path, data=None: native.request(path, data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(), wait_until='domcontentloaded')
                page.locator('[data-route=formation]').click()
                frame = page.frame_locator('#formation-iframe')
                frame.locator('#newBtn').click()
                tile = frame.locator('[data-grid="5"]')
                assert tile.locator('.grid-attribute').inner_text() == '属性：なし'
                tile.click()
                assert tile.locator('.grid-attribute').inner_text() == '属性：なし'
                frame.locator('[data-action="enable-effect"]').click()
                assert tile.locator('.grid-attribute').inner_text() == '属性：全属性'
                for code, name in [(1, '斬'), (2, '突'), (3, '打'), (4, '遠'), (0, '全属性')]:
                    frame.locator('#effectCondition').select_option(str(code))
                    assert tile.locator('.grid-attribute').inner_text() == f'属性：{name}'
                frame.locator('#effectCondition').select_option('2')
                assert tile.locator('.grid-attribute').inner_text() == '属性：突'
                frame.locator('#undoBtn').click()
                assert tile.locator('.grid-attribute').inner_text() == '属性：全属性'
                frame.locator('#redoBtn').click()
                assert tile.locator('.grid-attribute').inner_text() == '属性：突'
                frame.locator('[data-action="disable-effect"]').click()
                assert tile.locator('.grid-attribute').inner_text() == '属性：なし'
                assert tile.locator('.grid-attribute').is_visible()
                assert not errors, errors
                assert not requests, requests
            finally:
                browser.close()
    finally:
        native._close()



# UI ordering and imported-CSV behavior (same Formation data contract).
import csv
import io
from pathlib import Path
import re
from server.formation_csv import normalize_formation_csv

def _browser(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    native = NativeBridge(tmp_path)
    return playwright, native


def _setup_page(page, native):
    errors, requests = [], []
    page.on('pageerror', lambda error: errors.append(str(error)))
    page.on('request', lambda request: requests.append(request.url))
    page.expose_binding('native_request', lambda source, path, data=None: native.request(path, data))
    page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
    page.set_content(build_html(), wait_until='domcontentloaded')
    page.locator('[data-route=formation]').click()
    page.frame_locator('#formation-iframe').locator('#newBtn').wait_for()
    return errors, requests


def _add(page, name):
    frame = page.frame_locator('#formation-iframe')
    frame.locator('#newBtn').click()
    frame.locator('#formationName').fill(name)
    for cell in range(1, 6):
        frame.locator(f'[data-grid="{cell}"]').click()


def _order(frame):
    return frame.locator('.formation-item-title').all_inner_texts(), frame.locator('.formation-item-id').all_inner_texts()


@pytest.mark.browser
@pytest.mark.skipif(not CHROMIUM, reason='Chromiumがありません')
def test_browser_order_arrows_drag_and_csv(tmp_path):
    playwright, native = _browser(tmp_path)
    try:
        with playwright.sync_playwright() as play:
            browser = play.chromium.launch(headless=True, executable_path=CHROMIUM, args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width':1420,'height':900})
                errors, requests = _setup_page(page, native)
                frame = page.frame_locator('#formation-iframe')
                for name in ('先頭', '中央', '末尾'):
                    _add(page, name)
                assert _order(frame) == (['先頭', '中央', '末尾'], ['#1','#2','#3'])
                assert frame.locator('#formationId').get_attribute('readonly') is not None

                # Move third formation up: its ID becomes 2, and contents follow the row.
                frame.locator('[data-id="3"][data-move="-1"]').click()
                assert _order(frame) == (['先頭','末尾','中央'], ['#1','#2','#3'])
                assert frame.locator('#formationId').input_value() == '2'
                assert frame.locator('#formationName').input_value() == '末尾'

                # Drag the moved formation before the first; IDs and selection stay aligned.
                frame.locator('.formation-row').nth(1).drag_to(frame.locator('.formation-row').nth(0))
                assert _order(frame) == (['末尾','先頭','中央'], ['#1','#2','#3'])
                assert frame.locator('#formationId').input_value() == '1'

                frame.locator('#undoBtn').click()
                assert _order(frame) == (['先頭','末尾','中央'], ['#1','#2','#3'])
                frame.locator('#redoBtn').click()
                assert _order(frame) == (['末尾','先頭','中央'], ['#1','#2','#3'])

                # Search leaves the order untouched and disables reorder controls.
                frame.locator('#searchInput').fill('先頭')
                assert frame.locator('.formation-order-btn').count() == 2
                assert frame.locator('.formation-order-btn').first.is_disabled()
                frame.locator('#searchInput').fill('')

                frame.locator('#exportBtn').click()
                assert page.locator('#modal-host').get_by_text('./out/data/formation/formation.csv').is_visible()
                page.locator('[data-action=submit]').click()
                page.wait_for_timeout(300)
                output = tmp_path / 'out/data/formation/formation.csv'
                assert output.is_file()
                with output.open(encoding='utf-8-sig',newline='') as file:
                    saved = list(csv.reader(file))[1:]
                assert [(r[0],r[1]) for r in saved] == [('1','末尾'), ('2','先頭'), ('3','中央')]
                # Native autosave survives the iframe's complete destruction/recreation.
                page.locator('[data-route=motion]').click()
                page.locator('[data-route=formation]').click()
                restored = page.frame_locator('#formation-iframe')
                restored.get_by_text('自動保存から復元しました').wait_for(timeout=5000)
                assert _order(restored) == (['末尾','先頭','中央'],['#1','#2','#3'])
                assert not errors, errors
                assert not requests, requests
            finally:
                browser.close()
    finally:
        native._close()


@pytest.mark.browser
@pytest.mark.skipif(not CHROMIUM, reason='Chromiumがありません')
def test_import_renumbers_csv_in_row_order_and_delete_reindexes(tmp_path):
    playwright, native = _browser(tmp_path)
    try:
        with playwright.sync_playwright() as play:
            browser = play.chromium.launch(headless=True, executable_path=CHROMIUM,args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width':1400,'height':900})
                errors, requests = _setup_page(page,native)
                frame = page.frame_locator('#formation-iframe')
                # Older/arbitrary input IDs are accepted but are not used as output IDs.
                sample = ('ID,Name,Description,GridID1,Effect,GridID2,Effect,GridID3,Effect,GridID4,Effect,GridID5,Effect\n'
                          '20,青,,1,NONE,2,NONE,3,NONE,4,NONE,5,NONE\n'
                          '3,赤,,1,NONE,2,NONE,3,NONE,4,NONE,5,NONE\n'
                          '20,緑,,1,NONE,2,NONE,3,NONE,4,NONE,5,NONE\n')
                page.evaluate('csv => document.querySelector("#formation-iframe").contentWindow.postMessage({type:"formation_import",csv},"*")',sample)
                frame.locator('#importDialog').wait_for(state='visible')
                frame.locator('#importReplaceBtn').click()
                assert _order(frame) == (['青','赤','緑'],['#1','#2','#3'])
                frame.locator('[data-formation-id="2"]').click()
                frame.locator('#deleteBtn').click()
                frame.locator('#confirmOkBtn').click()
                assert _order(frame) == (['青','緑'], ['#1','#2'])
                frame.locator('#undoBtn').click()
                assert _order(frame) == (['青','赤','緑'], ['#1','#2','#3'])
                assert not errors, errors
                assert not requests, requests
            finally:
                browser.close()
    finally:
        native._close()


@pytest.mark.unit
def test_server_requires_ordered_auto_ids():
    header = 'ID,Name,Description,GridID1,Effect,GridID2,Effect,GridID3,Effect,GridID4,Effect,GridID5,Effect\n'
    tail = ',,1,NONE,2,NONE,3,NONE,4,NONE,5,NONE\n'
    accepted = header + '1,先頭' + tail + '2,次' + tail
    assert normalize_formation_csv(accepted).startswith(b'\xef\xbb\xbf')
    with pytest.raises(ValueError, match='連番'):
        normalize_formation_csv(header + '1,先頭' + tail + '3,次' + tail)
    assert normalize_formation_csv(header+'0,先頭'+tail+'42,次'+tail, protect_formulas=False, require_sequential_ids=False)
    with pytest.raises(ValueError, match='重複'):
        normalize_formation_csv(header+'42,先頭'+tail+'42,次'+tail, protect_formulas=False, require_sequential_ids=False)
    for name in ('='+'名'*19, '='+'𠮷'*9+'名'):
        with pytest.raises(ValueError, match='UTF-16'):
            normalize_formation_csv(header+'1,'+name+tail)
    assert normalize_formation_csv(header+'1,='+'名'*18+tail)
    desc = '='+('説'*255)
    with pytest.raises(ValueError, match='UTF-16'):
        normalize_formation_csv(header+'1,名称,'+desc+tail[1:])

@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROMIUM, reason='Chromium unavailable')
def test_legacy_formation_import_writes_only_to_new_location(tmp_path):
    """Importing a previous formation is explicit; saving cannot overwrite its source."""
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    legacy = tmp_path / LEGACY_FORMATION_CSV_PATH
    legacy.parent.mkdir(parents=True, exist_ok=True)
    legacy.write_text(CSV, encoding='utf-8')
    original = legacy.read_bytes()
    service = NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as pw:
            browser = pw.chromium.launch(headless=True, executable_path=CHROMIUM, args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width': 1350, 'height': 850})
                errors = []
                page.on('pageerror', lambda exc: errors.append(str(exc)))
                page.expose_binding('native_request', lambda source, path, data=None: service.request(path, data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(), wait_until='domcontentloaded')
                page.locator('[data-route=formation]').click()
                # Opening a newer CSV and cancelling must not silently accept its digest.
                saved = tmp_path / FORMATION_CSV_PATH
                saved.parent.mkdir(parents=True, exist_ok=True)
                saved.write_text(CSV, encoding='utf-8')
                page.locator('[data-action=formation-load]').click()
                frame = page.frame_locator('#formation-iframe')
                expect(frame.locator('#importDialog')).to_be_visible()
                frame.locator('#importReplaceBtn').click()
                page.wait_for_function('!!state.formationHash')
                digest = page.evaluate('state.formationHash')
                saved.write_text(CSV.replace('先頭','外部更新'), encoding='utf-8')
                page.locator('[data-action=formation-load]').click()
                expect(frame.locator('#importDialog')).to_be_visible()
                frame.locator('#importCancelBtn').click()
                assert page.evaluate('state.formationHash') == digest
                # Explicitly accept the updated source before importing the legacy data.
                page.locator('[data-action=formation-load]').click()
                expect(frame.locator('#importDialog')).to_be_visible()
                frame.locator('#importReplaceBtn').click()
                page.wait_for_function('(old)=>state.formationHash!==old',arg=digest)
                page.locator('[data-action=formation-load-legacy]').click()
                expect(frame.locator('#importDialog')).to_be_visible()
                frame.locator('#importReplaceBtn').click()
                expect(frame.locator('#formationName')).to_have_value('先頭')
                frame.locator('#exportBtn').click()
                expect(page.locator('#modal-host')).to_contain_text('./' + FORMATION_CSV_PATH)
                page.locator('[data-action=submit]').click()
                for _ in range(50):
                    if (tmp_path / FORMATION_CSV_PATH).read_bytes().startswith(b'\xef\xbb\xbf'):
                        break
                    page.wait_for_timeout(100)
                assert (tmp_path / FORMATION_CSV_PATH).is_file()
                assert legacy.read_bytes() == original
                assert (tmp_path / FORMATION_CSV_PATH).read_bytes().startswith(b'\xef\xbb\xbf')
                assert not errors, errors
            finally:
                browser.close()
    finally:
        service._close()
