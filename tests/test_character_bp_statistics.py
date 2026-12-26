"""BP-by-BP descriptive statistics are derived from the current unsaved CSV rows.

Source: design/game/character_master_csv.md, 14-column original CSV contract.
Speed is the numeric rank level (SS9=0 ... F-=32), not physical velocity.
"""
from __future__ import annotations

from browser_support import chromium_path

import shutil
from pathlib import Path

import pytest

from server.character_master import csv_bytes
from server.native_bridge import NativeBridge
from server.native_html import build_html


@pytest.fixture
def statistics_app(tmp_path: Path):
    data_dir = tmp_path / 'assets/data'
    data_dir.mkdir(parents=True)
    # All listed rows have a valid Skill1 reference; the browser may edit them.
    (data_dir / 'skill_master.csv').write_text(
        'ID,Name,Description,MainEffect,SubEffect,MainEffectLevel,SubEffectLevel,ProbabilityLevel\n'
        '11,,,ENEMY_ONE_ATTACK,,1,,\n', encoding='utf-8')

    def row(identifier, bp, hp, attack, defence, speed):
        return [identifier, 0, bp, hp, attack, defence, speed, 11, 0, 0, 0, 0, 0, 0]

    records = [
        row(1003, 9, 499, 30, 80, 30),
        row(1001, 9, 100, 10, 20, 0),
        row(1005, 99, 777, 50, 40, 7),
        row(1004, 9, 1000, 100, 120, 32),
        row(1002, 9, 301, 20, 40, 1),
        row(1006, 0, 555, 60, 70, 10),
    ]
    csv_file = data_dir / 'char.csv'
    csv_file.write_bytes(csv_bytes(records))
    bridge = NativeBridge(tmp_path)
    yield bridge, csv_file
    bridge._close()


@pytest.fixture
def stats_page(statistics_app):
    if not chromium_path():
        pytest.skip('Chromium is unavailable')
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    bridge, _ = statistics_app
    with playwright.sync_playwright() as p:
        browser = p.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width': 1380, 'height': 880})
            errors = []
            page.on('pageerror', lambda error: errors.append(str(error)))
            page.expose_binding('native_request', lambda source, path, data=None: bridge.request(path, data))
            page.evaluate('window.pywebview={api:{request:(path,data)=>window.native_request(path,data)}}')
            page.on('dialog', lambda dialog: dialog.accept())
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.locator('[data-route=character]').click()
            page.locator('#character-master-path').fill('assets/data/char.csv')
            page.locator('[data-action=character-open]').click()
            expect(page.locator('#character-master-status')).to_contain_text('6件')
            page.locator('[data-action=character-statistics]').click()
            expect(page.locator('#character-master-statistics')).to_be_visible()
            yield page
            assert not errors, errors
        finally:
            browser.close()


def stat_cell(page, bp: int, index: int, kind: str):
    return page.locator(f'#character-master-statistics-table tr[data-bp="{bp}"] [data-metric="{index}-{kind}"]')


@pytest.mark.browser
def test_bp_statistics_correct_for_odd_even_counts_and_speed_levels(stats_page):
    from playwright.sync_api import expect
    page = stats_page
    expect(page.locator('#character-master-statistics-table tbody tr')).to_have_count(3)
    assert page.locator('#character-master-statistics-table tbody tr').evaluate_all(
        '(rows)=>rows.map(row=>Number(row.dataset.bp))') == [0, 9, 99]
    assert page.locator('#character-master-statistics-table tr[data-bp="9"] td').first.inner_text() == '4'
    expect(stat_cell(page, 9, 3, 'mean')).to_have_text('475.00')
    expect(stat_cell(page, 9, 3, 'median')).to_have_text('400.00')
    expect(stat_cell(page, 9, 3, 'max')).to_have_text('1000')
    expect(stat_cell(page, 9, 3, 'min')).to_have_text('100')
    expect(stat_cell(page, 9, 4, 'mean')).to_have_text('40.00')
    expect(stat_cell(page, 9, 4, 'median')).to_have_text('25.00')
    expect(stat_cell(page, 9, 5, 'mean')).to_have_text('65.00')
    expect(stat_cell(page, 9, 5, 'median')).to_have_text('60.00')
    expect(stat_cell(page, 9, 6, 'mean')).to_have_text('15.75')
    expect(stat_cell(page, 9, 6, 'median')).to_have_text('15.50')
    expect(stat_cell(page, 9, 6, 'min')).to_have_text('SS9 (0)')
    expect(stat_cell(page, 9, 6, 'max')).to_have_text('F- (32)')
    expect(stat_cell(page, 0, 3, 'median')).to_have_text('555.00')
    expect(stat_cell(page, 99, 3, 'mean')).to_have_text('777.00')
    expect(page.locator('#character-master-statistics-status')).to_contain_text('集計対象 6件 / 除外 0件')


@pytest.mark.browser
def test_bp_statistics_track_edits_and_invalid_values_without_saving(stats_page, statistics_app):
    from playwright.sync_api import expect
    page = stats_page
    _, csv_file = statistics_app
    original = csv_file.read_bytes()
    page.locator('#character-master-search').fill('1001')
    expect(page.locator('#character-master-records .character-row')).to_have_count(1)
    expect(page.locator('#character-master-statistics-table tbody tr')).to_have_count(3)
    page.locator('#character-master-records .character-row').click()
    page.locator('[data-character-field="3"]').fill('200')
    expect(stat_cell(page, 9, 3, 'mean')).to_have_text('500.00')
    page.locator('[data-character-field="3"]').fill('')
    expect(page.locator('#character-master-statistics-status')).to_contain_text('集計対象 5件 / 除外 1件')
    expect(page.locator('#character-master-statistics-table tr[data-bp="9"] td').first).to_have_text('3')
    page.locator('[data-character-field="3"]').fill('200')
    page.locator('[data-character-field="2"]').fill('99')
    expect(page.locator('#character-master-statistics-table tr[data-bp="9"] td').first).to_have_text('3')
    expect(page.locator('#character-master-statistics-table tr[data-bp="99"] td').first).to_have_text('2')
    expect(page.locator('#character-master-status')).to_contain_text('未保存')
    assert csv_file.read_bytes() == original, 'Viewing/editing statistics must not persist CSV automatically.'


@pytest.mark.browser
def test_bp_statistics_add_delete_reload_and_not_dirty_from_display(stats_page, statistics_app):
    from playwright.sync_api import expect
    page = stats_page
    _, csv_file = statistics_app
    source = csv_file.read_bytes()
    expect(page.locator('#character-master-status')).to_contain_text('保存済み')
    page.locator('[data-action=character-statistics]').click()
    expect(page.locator('#character-master-statistics')).to_be_hidden()
    expect(page.locator('#character-master-status')).to_contain_text('保存済み')
    page.locator('[data-action=character-statistics]').click()
    page.locator('[data-action=character-add]').click()
    expect(page.locator('#character-master-statistics-table tr[data-bp="0"] td').first).to_have_text('2')
    page.locator('[data-action=character-delete]').click()
    expect(page.locator('#character-master-statistics-table tr[data-bp="0"] td').first).to_have_text('1')
    # Opening the original CSV rebuilds the table without writing any edited data.
    page.locator('[data-action=character-open]').click()
    expect(page.locator('#character-master-statistics-table tbody tr')).to_have_count(3)
    expect(page.locator('#character-master-statistics-status')).to_contain_text('集計対象 6件 / 除外 0件')
    assert csv_file.read_bytes() == source


@pytest.mark.browser
def test_bp_statistics_focuses_one_metric_and_preserves_data(stats_page):
    """BP/count and only the selected four statistics should be shown at once."""
    from playwright.sync_api import expect

    page = stats_page
    scroll = page.locator('#character-master-statistics-table')
    table = scroll.locator('table')
    buttons = page.locator('[data-action=character-stat-metric]')
    expect(buttons).to_have_count(4)
    assert buttons.all_text_contents() == ['HP', '攻撃', '防御', '速度']

    for metric, expected, column in [
        (0, '475.00', '3'),
        (1, '40.00', '4'),
        (2, '65.00', '5'),
        (3, '15.75', '6'),
    ]:
        buttons.nth(metric).click()
        expect(buttons.nth(metric)).to_have_attribute('aria-pressed', 'true')
        expect(table).to_have_attribute('aria-label', f'BP別{["HP", "攻撃", "防御", "速度"][metric]}統計')
        expect(scroll.locator('thead th:visible')).to_have_count(6)
        expect(scroll.locator('tr[data-bp="9"] > :visible')).to_have_count(6)
        expect(stat_cell(page, 9, int(column), 'mean')).to_be_visible()
        expect(stat_cell(page, 9, int(column), 'mean')).to_have_text(expected)
        for other in range(4):
            if other != metric:
                expect(stat_cell(page, 9, [3, 4, 5, 6][other], 'mean')).to_be_hidden()

    # Restoring the first tab must not alter the underlying statistics or CSV state.
    buttons.first.click()
    expect(stat_cell(page, 9, 3, 'mean')).to_have_text('475.00')
    expect(page.locator('#character-master-status')).to_contain_text('保存済み')


@pytest.mark.browser
def test_bp_statistics_header_contrast_and_sticky_bp_columns(stats_page):
    """Headers must remain readable in the dark theme and BP/count must not drift."""
    page = stats_page
    scroll = page.locator('#character-master-statistics-table')
    table = scroll.locator('table')
    result = table.evaluate('''(table) => {
        const header = table.querySelector('thead th');
        const first = table.querySelector('tbody tr > th');
        const second = table.querySelector('tbody tr > td');
        const parse = (value) => value.match(/[\\d.]+/g).slice(0,3).map(Number);
        const color = parse(getComputedStyle(header).color);
        const background = parse(getComputedStyle(header).backgroundColor);
        const luminance = (components) => components
            .map(n => n / 255)
            .map(n => n <= .04045 ? n / 12.92 : ((n + .055) / 1.055) ** 2.4)
            .reduce((sum, n, i) => sum + n * [.2126, .7152, .0722][i], 0);
        const fg = luminance(color), bg = luminance(background);
        return {
            contrast: (Math.max(fg, bg) + .05) / (Math.min(fg, bg) + .05),
            headerTop: getComputedStyle(header).top,
            bpPosition: getComputedStyle(first).position,
            countPosition: getComputedStyle(second).position,
            countLeft: getComputedStyle(second).left,
            columns: Array.from(table.querySelectorAll('thead th')).filter(cell => !cell.hidden).length,
        };
    }''')
    assert result['contrast'] >= 4.5, result
    assert result['headerTop'] == '0px'
    assert result['bpPosition'] == 'sticky'
    assert result['countPosition'] == 'sticky'
    assert result['countLeft'] == '72px'
    assert result['columns'] == 6

    # Horizontal scrolling is available on narrow screens without hiding BP/count.
    page.set_viewport_size({'width': 650, 'height': 640})
    result = scroll.evaluate('''(element) => {
        element.scrollLeft = element.scrollWidth;
        const row = element.querySelector('tbody tr');
        const bounds = element.getBoundingClientRect();
        const bp = row.querySelector('th').getBoundingClientRect();
        const count = row.querySelector('td').getBoundingClientRect();
        return {
            overflow: element.scrollWidth > element.clientWidth,
            bpLeft: bp.left - bounds.left,
            countLeft: count.left - bounds.left,
        };
    }''')
    assert result['overflow'], result
    assert abs(result['bpLeft'] - 1) < 3, result
    assert abs(result['countLeft'] - 73) < 3, result
