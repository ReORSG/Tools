"""End-to-end native-WebView-surrogate Quest index operations (Chromium)."""
from __future__ import annotations

from browser_support import chromium_path

import json
from pathlib import Path
import shutil

import pytest

from server.native_bridge import NativeBridge
from server.native_html import build_html

BASE = Path(__file__).resolve().parent


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_quest_editor_drag_name_and_auto_id(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    bridge = NativeBridge(tmp_path)
    folder = tmp_path/'out/quest'
    template = json.loads((BASE/'fixtures/quest/101.json').read_text(encoding='utf-8'))
    a = json.loads(json.dumps(template)); b = json.loads(json.dumps(template))
    a['wave1']['placement']['slots']['1']['id'] = 111
    b['wave1']['placement']['slots']['1']['id'] = 222
    (folder/'10.json').write_text(json.dumps(a), encoding='utf-8')
    (folder/'42.json').write_text(json.dumps(b), encoding='utf-8')
    from playwright.sync_api import expect
    with playwright.sync_playwright() as playwright_instance:
        browser = playwright_instance.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width':1380,'height':850})
            errors = []
            requests = []
            page.on('pageerror', lambda error: errors.append(str(error)))
            page.on('request', lambda request: requests.append(request.url))
            page.expose_binding('native_request',lambda src,path,data=None:bridge.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=quest]').click()
            expect(page.locator('[data-quest-item]')).to_have_count(2,timeout=10000)
            page.locator('[data-quest-title="out/quest/42.json"]').click()
            page.locator('#quest-title-value').fill('後半のクエスト')
            page.locator('[data-action=submit]').click()
            expect(page.locator('[data-quest-item="out/quest/42.json"]')).to_contain_text('後半のクエスト')
            assert not any('name' in val for val in a)
            assert (folder/'42.json').is_file()
            page.on('dialog',lambda dialog:dialog.accept())
            page.locator('[data-quest-item="out/quest/42.json"]').drag_to(
                page.locator('[data-quest-item="out/quest/10.json"]'))
            expect(page.locator('[data-quest-item="out/quest/1.json"]')).to_contain_text('後半のクエスト',timeout=15000)
            assert json.loads((folder/'1.json').read_text())['wave1']['placement']['slots']['1']['id']==222
            assert json.loads((folder/'2.json').read_text())['wave1']['placement']['slots']['1']['id']==111
            page.locator('[data-action=new-quest]').click()
            expect(page.locator('#editor')).to_contain_text('out/quest/3.json')
            assert not errors, errors
            assert not requests, requests
        finally:
            browser.close()
    bridge._close()
