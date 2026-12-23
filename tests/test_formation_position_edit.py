"""Grid relocation and overview visualise *saved positions*, not DOM implementation details."""

from browser_support import chromium_path
import csv
import shutil
from pathlib import Path

import pytest

from server.native_bridge import NativeBridge
from server.native_html import build_html

CHROMIUM = chromium_path()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROMIUM, reason='Chromiumがありません')
def test_formation_move_swap_grid_summary_and_csv_roundtrip(tmp_path):
    sync_api = pytest.importorskip('playwright.sync_api')
    bridge = NativeBridge(tmp_path)
    try:
        with sync_api.sync_playwright() as play:
            browser = play.chromium.launch(headless=True, executable_path=CHROMIUM, args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width': 1460, 'height': 950}, accept_downloads=True)
                errors = []
                page.on('pageerror', lambda error: errors.append(str(error)))
                page.expose_binding('native_request', lambda src, path, data=None: bridge.request(path, data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(), wait_until='domcontentloaded')
                page.locator('[data-route=formation]').click()
                frame = page.frame_locator('#formation-iframe')
                frame.locator('#newBtn').click()
                for grid in (1, 2, 3, 4, 5):
                    frame.locator(f'#board [data-grid="{grid}"]').click()

                def occupied_summary():
                    mini = frame.locator('.formation-mini-board')
                    assert mini.locator('.formation-mini-cell').count() == 9
                    return sorted(int(item) for item in mini.locator('.formation-mini-cell.filled').all_text_contents())

                assert occupied_summary() == [1, 2, 3, 4, 5]
                assert frame.locator('.formation-mini-board').first.evaluate('(el) => getComputedStyle(el).display') == 'grid'
                assert frame.locator('.formation-mini-cell').first.evaluate('(el) => el.getBoundingClientRect().width') > 0
                # An existing effect travels with the moved position.
                frame.locator('#board [data-grid="3"]').click()
                frame.locator('[data-action="enable-effect"]').click()
                frame.locator('#effectCondition').select_option('2')
                frame.locator('#effect-atk').fill('3')
                frame.locator('#effect-atk').blur()
                frame.locator('#positionDestination').select_option('7')
                assert occupied_summary() == [1, 2, 4, 5, 7]
                assert frame.locator('#board [data-grid="7"]').get_attribute('aria-pressed') == 'true'
                assert frame.locator('#board [data-grid="7"] .grid-attribute').inner_text() == '属性：突'
                # The destination is already occupied: swap, keeping both positions.
                frame.locator('#board [data-grid="4"]').click()
                frame.locator('[data-action="enable-effect"]').click()
                frame.locator('#effectCondition').select_option('4')
                frame.locator('#effect-def').fill('2')
                frame.locator('#effect-def').blur()
                frame.locator('#board [data-grid="7"]').drag_to(frame.locator('#board [data-grid="4"]'))
                assert occupied_summary() == [1, 2, 4, 5, 7]
                assert frame.locator('#board [data-grid="4"] .grid-attribute').inner_text() == '属性：突'
                assert frame.locator('#board [data-grid="7"] .grid-attribute').inner_text() == '属性：遠'
                assert frame.locator('#positionDestination').input_value() == '4'

                # An undo restores the two original effect locations, and redo re-applies swap.
                frame.locator('#undoBtn').click()
                assert frame.locator('#board [data-grid="7"] .grid-attribute').inner_text() == '属性：突'
                assert frame.locator('#board [data-grid="4"] .grid-attribute').inner_text() == '属性：遠'
                frame.locator('#redoBtn').click()
                assert frame.locator('#board [data-grid="4"] .grid-attribute').inner_text() == '属性：突'
                assert frame.locator('#board [data-grid="7"] .grid-attribute').inner_text() == '属性：遠'

                frame.locator('#exportBtn').click()
                page.locator('#modal-host [data-action=submit]').click()
                saved = tmp_path / 'out/assets/data/formation/formation.csv'
                import time
                deadline = time.time() + 8
                while not saved.is_file() and time.time() < deadline:
                    page.wait_for_timeout(100)
                assert saved.is_file()
                with saved.open(encoding='utf-8-sig', newline='') as handle:
                    row = list(csv.reader(handle))[1]
                # Ordered by GridID, five unique slots.
                assert [int(row[i]) for i in (3, 5, 7, 9, 11)] == [1, 2, 4, 5, 7]
                assert row[8] == 'BATTLE_PIERCE_ATKUP3', row
                assert row[12] == 'BATTLE_RANGED_DEFUP2', row
                assert not errors, errors
            finally:
                browser.close()
    finally:
        bridge._close()


@pytest.mark.browser
@pytest.mark.skipif(not CHROMIUM, reason='Chromiumがありません')
def test_formation_grid_summary_independent_for_each_row(tmp_path):
    sync_api = pytest.importorskip('playwright.sync_api')
    bridge = NativeBridge(tmp_path)
    try:
        with sync_api.sync_playwright() as play:
            browser = play.chromium.launch(headless=True, executable_path=CHROMIUM, args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width': 1440, 'height': 900})
                errors = []
                page.on('pageerror', lambda exc: errors.append(str(exc)))
                page.expose_binding('native_request', lambda src, path, data=None: bridge.request(path, data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(), wait_until='domcontentloaded')
                page.locator('[data-route=formation]').click()
                frame = page.frame_locator('#formation-iframe')
                for grids in ((1, 5, 9), (2, 4, 8)):
                    frame.locator('#newBtn').click()
                    for grid in grids:
                        frame.locator(f'#board [data-grid="{grid}"]').click()
                rows = frame.locator('.formation-row')
                assert rows.count() == 2
                def filled(n):
                    return sorted(int(x) for x in rows.nth(n).locator('.formation-mini-cell.filled').all_text_contents())
                assert filled(0) == [1, 5, 9]
                assert filled(1) == [2, 4, 8]
                frame.locator('[data-formation-id="1"]').click()
                frame.locator('#board [data-grid="1"]').click()
                frame.locator('#positionDestination').select_option('6')
                assert filled(0) == [5, 6, 9]
                assert filled(1) == [2, 4, 8]
                # The narrow layout uses a horizontal catalogue. A row wrapper
                # must retain the width of the card AND its ordering controls.
                page.set_viewport_size({'width':760,'height':650})
                listing = frame.locator('#formationList')
                assert listing.evaluate('el=>getComputedStyle(el).display') == 'flex'
                original = rows.first.bounding_box()['width']
                assert original >= 230
                from server.formation_csv import HEADERS
                source = tmp_path / 'out/assets/data/formation/formation.csv'
                with source.open('w', encoding='utf-8', newline='') as handle:
                    writer = csv.writer(handle)
                    writer.writerow(HEADERS)
                    writer.writerows([[i, f'編成{i:03d}', '', 1, 'NONE', '', '', '', '', '', '', '', ''] for i in range(1, 102)])
                page.locator('[data-action=formation-load]').click()
                frame.locator('#importReplaceBtn').click()
                from playwright.sync_api import expect
                expect(rows).to_have_count(101)
                measured = listing.evaluate("""el=>({width:el.clientWidth, scroll:el.scrollWidth,
                    rows:[...el.querySelectorAll('.formation-row')].map(row=>({width:row.getBoundingClientRect().width,
                    controls:row.querySelector('.formation-order-controls').getBoundingClientRect().width,
                    card:row.querySelector('.formation-item').getBoundingClientRect().width}))})""")
                assert measured['scroll'] > measured['width'] > 0
                assert all(abs(row['width']-original)<=1 and row['controls']>=23 and row['card']>=190 for row in measured['rows']), measured['rows'][:2]
                listing.evaluate('el=>el.scrollLeft=el.scrollWidth')
                expect(rows.last).to_be_in_viewport()
                rows.last.locator('.formation-item').click()
                expect(frame.locator('#formationName')).to_have_value('編成101')
                # Desktop: the same records use a vertical catalogue.
                page.set_viewport_size({'width':1440,'height':900})
                assert listing.evaluate('el=>el.scrollHeight>el.clientHeight')
                listing.evaluate('el=>el.scrollTop=el.scrollHeight')
                expect(rows.last).to_be_in_viewport()
                assert not errors, errors
            finally:
                browser.close()
    finally:
        bridge._close()
