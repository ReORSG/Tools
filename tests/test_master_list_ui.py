"""Master pagination and read diagnostics in WebView HTML."""

from browser_support import chromium_path
import csv
import shutil
import pytest
from server.character_master import COLUMNS as CHARACTER_COLUMNS
from server.extra_masters import COLUMNS as EXTRA_COLUMNS, DEFAULTS
from server.native_bridge import NativeBridge
from server.native_html import build_html

CHROME = chromium_path()
pytestmark = pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
PAGE_SIZE = 50
VALID = {
    'offline_item': ['アイテム', 'item.png'],
    'character': [0, 9, 120, 200, 30, 0, 11, 12, 0, 0, 7, 8, 9],
    'skill': ['範囲攻撃', '説明', 'RND_3', '', '1', '0', '0'],
    'ability': ['集中攻撃', '説明', 'SELF_BUFF_ATK', 'ALWAYS', '1', ''],
    'tactics': ['戦術', '説明', '4', 'PARTY_ALL', 'Time', '5', 'BUFF_ATK', '5', '0'],
}

@pytest.mark.browser
@pytest.mark.parametrize('kind', VALID)
@pytest.mark.parametrize('viewport', [(1280, 900), (760, 650)])
def test_master_list_and_diagnostic_buttons(tmp_path, kind, viewport):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    character = kind == 'character'
    prefix = 'character-master' if character else 'master-csv'
    action = 'character' if character else 'master-csv'
    route = kind if character else kind + 'master'
    row_selector = '[data-character-index]' if character else '[data-master-index]'
    list_id = 'character-master-records' if character else 'master-csv-list'
    relative = f'out/assets/data/{kind}/{kind}_master.csv' if character else DEFAULTS[kind]
    source = tmp_path / relative
    source.parent.mkdir(parents=True, exist_ok=True)
    columns = CHARACTER_COLUMNS if character else EXTRA_COLUMNS[kind]
    records = [[i, *VALID[kind]] for i in range(1001, 1001 + PAGE_SIZE * 2 + 1)]
    def write_csv(data):
        with source.open('w', encoding='utf-8', newline='') as f:
            writer = csv.writer(f)
            writer.writerow(columns)
            writer.writerows(data)
    write_csv(records)
    bridge = NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as pw:
            browser = pw.chromium.launch(executable_path=CHROME, headless=True, args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width': viewport[0], 'height': viewport[1]})
                errors = []
                page.on('pageerror', lambda error: errors.append(str(error)))
                page.expose_binding('native_request', lambda _, endpoint, data=None: bridge.request(endpoint, data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(), wait_until='domcontentloaded')
                page.locator(f'[data-route={route}]').click()
                expect(page.locator(f'#{prefix}-path')).to_have_value(relative)
                page.locator(f'[data-action={action}-open]').click()
                rows = page.locator(row_selector)
                listing = page.locator(f'#{list_id}')
                label = page.locator(f'#{prefix}-page')
                prev = page.locator(f'#{prefix}-prev')
                next_ = page.locator(f'#{prefix}-next')
                search = page.locator(f'#{prefix}-search')
                expect(rows).to_have_count(PAGE_SIZE)
                expect(label).to_have_text('1/3ページ（1～50 / 101件）')
                natural_row_height = rows.first.bounding_box()['height']
                assert rows.last.bounding_box()['height'] == pytest.approx(natural_row_height,abs=1)
                expect(prev).to_be_disabled()
                assert listing.evaluate('(n)=>n.clientHeight<n.scrollHeight && getComputedStyle(n).overflowY==="auto"')
                detail = page.locator(f'#{prefix}-detail')
                def outer_position():
                    return detail.evaluate("""n=>({top:n.getBoundingClientRect().top,
                        panel:n.closest('.panel').scrollTop,
                        screen:n.closest('.editor-screen').scrollTop,
                        workspace:n.closest('.workspace').scrollTop, window:window.scrollY})""")
                def scroll_top():
                    return listing.evaluate('n=>n.scrollTop')
                initial = outer_position()
                # Real wheel events: scroll to the bottom, then attempt to scroll past it.
                listing.hover()
                page.mouse.wheel(0, 5000)
                page.wait_for_function('n=>n.scrollTop >= n.scrollHeight-n.clientHeight-1', arg=listing.element_handle())
                bottom = scroll_top()
                assert bottom > 0
                page.mouse.wheel(0, 1000)
                page.wait_for_timeout(150)
                assert outer_position() == initial
                rows.last.click()
                expect(rows.last).to_have_class('character-row selected')
                assert scroll_top() == bottom
                assert outer_position() == initial
                rows.nth(PAGE_SIZE-2).click()
                expect(rows.nth(PAGE_SIZE-2)).to_have_class('character-row selected')
                assert scroll_top() == bottom
                assert outer_position() == initial
                # Keyboard navigation crosses a page boundary without scrolling the workspace.
                rows.last.focus()
                page.keyboard.press('ArrowDown')
                expect(label).to_have_text('2/3ページ（51～100 / 101件）')
                expect(rows.first).to_have_class('character-row selected')
                expect(rows.first).to_be_focused()
                assert outer_position() == initial
                page.keyboard.press('ArrowUp')
                expect(rows.last).to_have_class('character-row selected')
                assert outer_position() == initial
                next_.click()
                assert scroll_top() == 0
                assert outer_position() == initial
                expect(rows).to_have_count(PAGE_SIZE)
                expect(label).to_have_text('2/3ページ（51～100 / 101件）')
                expect(rows.first).to_contain_text('1051')
                next_.click()
                expect(rows).to_have_count(1)
                assert rows.first.bounding_box()['height'] == pytest.approx(natural_row_height,abs=1)
                expect(label).to_have_text('3/3ページ（101～101 / 101件）')
                expect(next_).to_be_disabled()
                prev.click()
                expect(rows).to_have_count(PAGE_SIZE)
                search.fill('1101')
                expect(rows).to_have_count(1)
                expect(label).to_have_text('1/1ページ（1～1 / 1件）')
                search.fill('NO_MATCH')
                expect(rows).to_have_count(0)
                expect(label).to_have_text('1/1ページ（0～0 / 0件）')
                search.fill('')
                expect(rows).to_have_count(PAGE_SIZE)
                assert scroll_top() == 0
                assert outer_position() == initial
                # Load a fixture with a nearly full final page and append a row.
                write_csv(records + [[i, *VALID[kind]] for i in range(1102, 1150)])
                page.locator(f'[data-action={action}-open]').click()
                expect(label).to_have_text('1/3ページ（1～50 / 149件）')
                page.locator(f'[data-action={action}-add]').click()
                expect(label).to_have_text('3/3ページ（101～150 / 150件）')
                expect(rows.last).to_have_class('character-row selected')
                assert listing.evaluate('n=>Math.abs(n.scrollHeight-n.clientHeight-n.scrollTop)<=1')
                assert outer_position() == initial
                listing.hover()
                page.mouse.wheel(0, -5000)
                page.wait_for_function('n=>n.scrollTop===0', arg=listing.element_handle())
                page.mouse.wheel(0, -1000)
                page.wait_for_timeout(150)
                assert outer_position() == initial
                page.on('dialog', lambda d: d.accept())
                bad = [r.copy() for r in records]
                bad[0][0] = -1
                write_csv(bad)
                before = source.read_bytes()
                page.locator(f'[data-action={action}-open]').click()
                dialog = page.get_by_role('dialog', name='CSVの形式・入力値の詳細')
                expect(dialog).to_be_visible()
                expect(dialog.get_by_role('button')).to_have_count(1)
                expect(dialog.get_by_role('button', name='閉じる')).to_be_focused()
                page.keyboard.press('Tab')
                expect(dialog.get_by_role('button', name='閉じる')).to_be_focused()
                page.keyboard.press('Escape')
                expect(dialog).to_have_count(0)
                expect(rows).to_have_count(PAGE_SIZE)
                expect(rows.first).to_contain_text('-1')
                assert source.read_bytes() == before
                page.locator(f'[data-action={action}-open]').click()
                expect(dialog).to_be_visible()
                dialog.get_by_role('button', name='閉じる').click()
                expect(dialog).to_have_count(0)
                assert not errors, errors
            finally:
                browser.close()
    finally:
        bridge._close()
