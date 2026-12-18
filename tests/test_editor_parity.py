"""Behavioral comparisons for non-Scene tools supplied by the user.

These tests exercise the in-memory WebView HTML and direct Python bridge.
They do not claim full parity with the provided Tk GUI tools.
"""
from __future__ import annotations

from browser_support import chromium_path

import json
import plistlib
import re
import shutil
from pathlib import Path

import pytest
from server.native_bridge import NativeBridge
from server.native_html import build_html

ROOT=Path(__file__).resolve().parents[1]


def chrome(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    if not chromium_path():pytest.skip('Chromiumがありません')
    service=NativeBridge(tmp_path)
    playwright=pw.sync_playwright().start()
    browser=playwright.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
    page=browser.new_page(viewport={'width':1440,'height':900})
    errors=[];network=[]
    page.on('pageerror',lambda error:errors.append(str(error)))
    page.on('request',lambda request:network.append(request.url))
    page.expose_binding('native_request',lambda source,path,data=None:service.request(path,data))
    page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
    page.set_content(build_html(),wait_until='domcontentloaded')
    return service,playwright,browser,page,errors,network


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_quest_fixed_multi_wave_duplication_and_save(tmp_path):
    from playwright.sync_api import expect
    (tmp_path/'out/quest').mkdir(parents=True)
    (tmp_path/'out/quest/101.json').write_bytes((ROOT/'tests/fixtures/quest/101.json').read_bytes())
    service,pw,browser,page,errors,network=chrome(tmp_path)
    try:
        page.locator('[data-route=quest]').click()
        page.locator('[data-file="out/quest/101.json"]').click()
        page.locator('#quest-grid [data-quest-slot="1"]').click()
        expect(page.locator('#enemy-id')).to_have_value('9001')
        page.locator('[data-multi-slot="5"]').check()
        expect(page.locator('#quest-grid [data-quest-slot="5"]')).to_contain_text('9001')
        page.locator('[data-action=quest-copy-wave]').click()
        expect(page.locator('#quest-wave')).to_have_value('wave2')
        page.locator('[data-action=quest-wave-down]').click()
        expect(page.locator('#quest-wave')).to_have_value('wave3')
        page.locator('[data-action=doc-save]').click()
        page.wait_for_timeout(500)
        content=json.loads((tmp_path/'out/quest/101.json').read_text(encoding='utf-8'))
        assert len(content)==6
        assert content['clear_rewards']==[]
        assert content['enemy_status']['9001']['gold']==10
        assert content['wave3']['placement']['slots']['1']['id']==9001
        assert content['wave3']['placement']['slots']['1']['multi']==[5]
        assert not network,network
        assert not errors,errors
    finally:
        browser.close();pw.stop();service._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_atlas_overview_sprite_selection_and_texture_pixels(tmp_path):
    from playwright.sync_api import expect
    for name in ('synthetic.plist','synthetic.png'):
        (tmp_path/'assets').mkdir(exist_ok=True)
        (tmp_path/'assets'/name).write_bytes((ROOT/'tests/fixtures/motion'/name).read_bytes())
    # Real atlas with many sprite records sharing the fixture texture.
    atlas_path = tmp_path / 'assets/synthetic.plist'
    atlas = plistlib.loads(atlas_path.read_bytes())
    source = atlas['frames']['synthetic_body.png']
    atlas['frames'].update({f'extra_{i:03d}.png': source for i in range(150)})
    atlas_path.write_bytes(plistlib.dumps(atlas))
    service,pw,browser,page,errors,network=chrome(tmp_path)
    try:
        page.locator('[data-route=atlas]').click()
        page.get_by_text('synthetic.plist', exact=False).first.click()
        expect(page.locator('#atlas-sheet')).to_be_visible()
        rows = page.locator('#atlas-list [data-sprite]')
        listing = page.locator('#atlas-list')
        search = page.locator('#atlas-search')
        expect(rows).to_have_count(152)
        for width, height in ((1440, 900), (900, 600)):
            page.set_viewport_size({'width': width, 'height': height})
            search.fill('extra_000.png')
            expect(rows).to_have_count(1)
            natural = rows.first.bounding_box()['height']
            search.fill('extra_')
            expect(rows).to_have_count(150)
            geometry = listing.evaluate("""el=>({height:el.clientHeight,scroll:el.scrollHeight,
              paneBottom:el.parentElement.getBoundingClientRect().bottom,
              bottom:el.getBoundingClientRect().bottom,
              rows:[...el.children].map(row=>({h:row.getBoundingClientRect().height,
                bottom:row.getBoundingClientRect().bottom, subtitle:row.querySelector('small').getBoundingClientRect().bottom}))})""")
            assert geometry['scroll'] > geometry['height'] > 0
            assert geometry['paneBottom'] - geometry['bottom'] <= 2, geometry
            assert all(abs(row['h']-natural)<=1 and row['subtitle']<=row['bottom'] for row in geometry['rows'])
            before = search.bounding_box()
            listing.evaluate('el=>el.scrollTop=el.scrollHeight')
            expect(rows.last).to_be_in_viewport()
            assert search.bounding_box() == before
        page.set_viewport_size({'width':1440,'height':900})
        search.fill('synthetic_body.png')
        rows.first.click()
        expect(page.locator('#atlas-details img')).to_have_attribute('src', re.compile('^data:image/png;base64,'))
        page.locator('#atlas-labels').check()
        expect(page.locator('#atlas-labels')).to_be_checked()
        page.locator('#atlas-search').fill('unmatched_file_name_xyz')
        expect(page.locator('#atlas-list [data-sprite]')).to_have_count(0)
        assert not network,network
        assert not errors,errors
    finally:
        browser.close();pw.stop();service._close()

@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_quest_enemy_explicit_sprite_source(tmp_path):
    """Quest sprite is resolved from Enemy ID without manual path selection."""
    from playwright.sync_api import expect
    (tmp_path/'out/quest').mkdir(parents=True)
    (tmp_path/'out/quest/101.json').write_bytes((ROOT/'tests/fixtures/quest/101.json').read_bytes())
    sprites=tmp_path/'assets/image/character/sprite'
    sprites.mkdir(parents=True)
    sources=ROOT/'tests/fixtures/motion'
    (sprites/'mini_9001_l.ExportJson').write_bytes((sources/'synthetic.ExportJson').read_bytes())
    for name in ('synthetic.plist','synthetic.png'):
        (sprites/name).write_bytes((sources/name).read_bytes())
    service,pw,browser,page,errors,network=chrome(tmp_path)
    try:
        page.locator('[data-route=quest]').click()
        page.locator('[data-file="out/quest/101.json"]').click()
        page.locator('#quest-grid [data-quest-slot="1"]').click()
        expect(page.locator('.quest-sprite-bar .muted')).to_contain_text('mini_9001_l.ExportJson')
        expect(page.locator('#quest-sprite-preview')).to_have_attribute('src',re.compile(r'^data:image/png;base64,'),timeout=8000)
        assert not network,network
        assert not errors,errors
    finally:
        browser.close();pw.stop();service._close()
