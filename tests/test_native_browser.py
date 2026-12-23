"""Chromium surrogate test: embedded HTML + mock native bridge, no URL requests.

This is not a substitute for a real Windows Edge WebView2 smoke test.
"""
from __future__ import annotations

from browser_support import chromium_path

from pathlib import Path
import shutil
import re

import pytest

from server.native_bridge import NativeBridge
from server.native_html import build_html

ROOT=Path(__file__).resolve().parents[1]


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_six_tools_and_autosave_without_network(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    service=NativeBridge(tmp_path)
    with playwright.sync_playwright() as play:
        browser=play.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1365,'height':820})
            errors=[];requests=[]
            page.on('pageerror',lambda err:errors.append(str(err)))
            page.on('request',lambda req:requests.append(req.url))
            page.expose_binding('native_request',lambda source,path,data=None:service.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-action=motion-play]').wait_for(timeout=6000)
            for route in ('home','dictionary','atlas','quest','scene','motion','formation'):
                page.locator(f'[data-route={route}]').click()
                page.wait_for_timeout(150)
                assert page.locator('#view').inner_text().strip()
                assert page.locator(f'[data-route={route}]').evaluate(
                    'element => element.classList.contains("active") && element.getBoundingClientRect().width > 0'
                )
            page.locator('[data-route=dictionary]').click()
            page.locator('[data-action=dictionary-preview]').click()
            from playwright.sync_api import expect
            expect(page.locator('.dictionary-results tbody tr')).to_have_count(10)
            assert page.locator('.dictionary-results tbody').get_by_text('新規',exact=True).count()==10
            assert not (tmp_path/'out/dict/png/assets_dict.json').exists()
            page.locator('[data-action=dictionary-generate]').click()
            dialog=page.get_by_role('dialog')
            expect(dialog.get_by_text('out/dict/png/assets_dict.json',exact=True)).to_be_visible()
            dialog.get_by_role('button',name='生成する').click()
            expect(page.locator('.dictionary-results tbody').get_by_text('変更なし',exact=True)).to_have_count(10)
            assert (tmp_path/'out/dict/png/assets_dict.json').is_file()
            page.locator('[data-route=formation]').click()
            frame=page.frame_locator('#formation-iframe')
            frame.get_by_text('最初のフォーメーションを作成').click()
            page.wait_for_timeout(500)
            assert (tmp_path/'out/.development_tool_suite/formation_state.json').is_file()
            page.locator('[data-route=motion]').click()
            page.locator('[data-route=formation]').click()
            frame=page.frame_locator('#formation-iframe')
            frame.get_by_text('自動保存から復元しました').wait_for(timeout=6000)
            assert 'フォーメーション 1' in frame.locator('body').inner_text()
            assert errors==[]
            assert requests==[],requests
        finally:
            browser.close()
    service._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_sprite_png_and_motion_frame_use_native_bridge(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    service=NativeBridge(tmp_path)
    examples=ROOT/'tests/fixtures/motion'
    for name in ('synthetic.ExportJson','synthetic.plist','synthetic.png'):
        (tmp_path/'assets'/name).write_bytes((examples/name).read_bytes())
    with playwright.sync_playwright() as play:
        browser=play.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1300,'height':800})
            errors=[];network=[]
            page.on('pageerror',lambda exc:errors.append(str(exc)))
            page.on('request',lambda r:network.append(r.url))
            page.expose_binding('native_request',lambda source,path,data=None:service.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=atlas]').click()
            page.get_by_text('synthetic.plist', exact=False).first.click()
            page.locator('[data-sprite]').first.click()
            from playwright.sync_api import expect
            expect(page.locator('#atlas-details .atlas-sprite-preview img')).to_have_attribute('src',re.compile(r'^data:image/png;base64,'),timeout=7000)
            page.locator('[data-route=motion]').click()
            page.locator('[data-action=motion-select-asset]').click()
            page.locator('#motion-asset-path').select_option('assets/synthetic.ExportJson')
            page.locator('[data-action=submit]').click()
            expect(page.locator('#motion-preview')).to_have_attribute('src',re.compile(r'^data:image/png;base64,'),timeout=10000)
            # A valid data URI can still contain a blank or corrupt frame.
            decoded = page.evaluate('''async () => {
                const image = document.querySelector('#motion-preview');
                await image.decode();
                const canvas = document.createElement('canvas');
                canvas.width = image.naturalWidth;
                canvas.height = image.naturalHeight;
                const ctx = canvas.getContext('2d', {willReadFrequently:true});
                ctx.drawImage(image, 0, 0);
                const rgba = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
                let visiblePixels = 0;
                for (let i=3; i<rgba.length; i+=4) if (rgba[i] > 0) visiblePixels++;
                return {width:canvas.width, height:canvas.height, visiblePixels};
            }''')
            assert decoded['width'] > 0 and decoded['height'] > 0 and decoded['visiblePixels'] > 0, decoded
            assert not errors,errors
            assert not network,network
        finally:
            browser.close()
    service._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_formation_frame_workspace_shortcuts(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    service=NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as play:
            browser=play.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1280,'height':800})
                page.expose_binding('native_request',lambda source,path,data=None:service.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=formation]').click()
                frame=page.frame_locator('#formation-iframe')
                frame.locator('#newBtn').click()
                frame.locator('#newBtn').press('Control+k')
                expect(page.get_by_role('dialog',name='ツールを検索')).to_be_visible()
                page.keyboard.press('Escape')
                frame.locator('#newBtn').press('F1')
                expect(page.get_by_role('dialog',name='キーボード操作')).to_be_visible()
                page.keyboard.press('Escape')
                for grid in (1,2,3,4,5):
                    frame.locator(f'#board [data-grid="{grid}"]').click()
                frame.locator('#exportBtn').press('Control+s')
                expect(page.get_by_role('dialog',name='編成CSVを保存')).to_be_visible()
                page.keyboard.press('Escape')
                assert not (tmp_path/'out/assets/data/formation/formation.csv').exists()
            finally:
                browser.close()
    finally:
        service._close()
