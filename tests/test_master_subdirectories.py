"""Regression tests for per-master CSV directories.

The editor must not flatten assets/data/<kind>/ or change old files silently.
"""

from browser_support import chromium_path
from pathlib import Path
import shutil

import pytest

from server.character_master import (
    DEFAULT_PATH as CHARACTER_DEFAULT, _read_skill_ids, csv_bytes,
    master_files as character_files, save_master as save_character,
)
from server.extra_masters import COLUMNS, DEFAULTS, files as extra_files, metadata
from server.gacha_tables import master_files as gacha_files
from server.native_bridge import NativeBridge
from server.native_html import build_html


SKILL_HEADER = ','.join(COLUMNS['skill']) + '\n'
SKILL_ROW = '11,,,ENEMY_ONE_ATTACK,,1,0,0\n'
CHARACTER_ROW = [1001, 0, 9, 120, 20, 10, 0, 11, 0, 0, 0, 0, 0, 0]


def make_file(root: Path, relative: str, value: str = '') -> None:
    file = root / relative
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(value, encoding='utf-8')


@pytest.mark.unit
def test_canonical_defaults_include_master_kind_directory():
    assert CHARACTER_DEFAULT == 'out/data/character/character_master.csv'
    for kind in ('skill', 'ability', 'tactics'):
        expected = f'out/data/{kind}/{kind}_master.csv'
        assert DEFAULTS[kind] == expected
        assert metadata(kind)['default_path'] == expected


@pytest.mark.integration
@pytest.mark.parametrize('kind', ('skill', 'ability', 'tactics'))
def test_each_file_list_scans_its_own_directory_in_both_asset_roots(tmp_path, kind):
    # Any CSV name is valid in that folder, not just the canonical filename.
    first = f'assets/data/{kind}/a.csv'
    second = f'out/data/{kind}/b.csv'
    unrelated = 'assets/data/character/not_this_master.csv'
    make_file(tmp_path, first)
    make_file(tmp_path, second)
    make_file(tmp_path, unrelated)
    for other in ('skill', 'ability', 'tactics'):
        if other != kind:
            make_file(tmp_path, f'assets/data/{other}/unrelated.csv')
    actual = [entry['path'] for entry in extra_files(tmp_path, kind)['files']]
    assert actual == [second, first]
    assert unrelated not in actual


@pytest.mark.integration
def test_character_file_list_finds_both_nested_roots_without_other_masters(tmp_path):
    make_file(tmp_path, 'assets/data/character/characters.csv')
    make_file(tmp_path, 'out/data/character/more.csv')
    make_file(tmp_path, 'assets/data/skill/skill_master.csv')
    actual = [entry['path'] for entry in character_files(tmp_path)['files']]
    assert actual == ['out/data/character/more.csv', 'assets/data/character/characters.csv']
    assert not any('/skill/' in value for value in actual)
    # Gacha should continue to discover the same nested Character CSV paths.
    gacha = [entry['path'] for entry in gacha_files(tmp_path)['files']]
    assert all(path in gacha for path in actual)


@pytest.mark.integration
@pytest.mark.compatibility
def test_new_skill_file_has_priority_over_legacy_when_validating_character(tmp_path):
    make_file(tmp_path, 'assets/data/skill_master.csv', SKILL_HEADER + '99,,,ENEMY_ONE_ATTACK,,1,0,0\n')
    make_file(tmp_path, 'out/data/skill/skill_master.csv', SKILL_HEADER + SKILL_ROW)
    assert _read_skill_ids(tmp_path) == {11}
    result = save_character(tmp_path, {
        'path': CHARACTER_DEFAULT, 'rows': [CHARACTER_ROW], 'expected_sha256': None,
    })
    assert result['path'] == CHARACTER_DEFAULT
    assert (tmp_path / CHARACTER_DEFAULT).read_bytes() == csv_bytes([CHARACTER_ROW])
    assert (tmp_path / 'assets/data/skill_master.csv').is_file()


@pytest.mark.integration
@pytest.mark.compatibility
def test_legacy_flat_skill_reference_still_supported_explicitly(tmp_path):
    make_file(tmp_path, 'assets/data/skill_master.csv', SKILL_HEADER + SKILL_ROW)
    assert _read_skill_ids(tmp_path) == {11}
    make_file(tmp_path, 'out/data/skill/skill_master.csv', SKILL_HEADER + '12,,,H_LINE,,1,0,0\n')
    assert _read_skill_ids(tmp_path) == {12}


@pytest.mark.browser
@pytest.mark.skipif(chromium_path() is None, reason='Chromium unavailable')
def test_browser_master_editors_present_nested_defaults(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    service = NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as pw:
            browser = pw.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width': 1400, 'height': 900})
                errors = []
                page.on('pageerror', lambda exc: errors.append(str(exc)))
                page.expose_binding('native_request', lambda source, path, data=None: service.request(path, data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(), wait_until='domcontentloaded')
                for route, field, expected in (
                    ('character', '#character-master-path', CHARACTER_DEFAULT),
                    *((kind+'master', '#master-csv-path', DEFAULTS[kind]) for kind in ('skill','ability','tactics','offline_item')),
                ):
                    page.locator(f'[data-route={route}]').click()
                    expect(page.locator(field)).to_have_value(expected)
                assert not errors, errors
            finally:
                browser.close()
    finally:
        service._close()
