"""Ensure explorer widths are independent of selected tools, files and labels.

These browser assertions test actual DOM geometry, not source CSS strings.
"""
from __future__ import annotations

from browser_support import chromium_path

import json
import shutil
from pathlib import Path

import pytest

from server.native_bridge import NativeBridge
from server.native_html import build_html
from support import fixture


@pytest.mark.browser
@pytest.mark.parametrize('viewport,expected', [(1365, 232), (900, 188), (660, 160)])
@pytest.mark.skipif(not chromium_path(), reason='Chromium unavailable')
def test_explorer_width_is_fixed_across_tool_and_selection(viewport, expected, tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    fixture(tmp_path)
    quest_dir=tmp_path/'out/quest';quest_dir.mkdir(parents=True,exist_ok=True)
    quest_source=Path(__file__).parent/'fixtures/quest/101.json'
    (quest_dir/'1.json').write_bytes(quest_source.read_bytes())
    titles=tmp_path/'out/.development_tool_suite/quest_titles.json';titles.parent.mkdir(parents=True,exist_ok=True)
    long_title='長いクエスト名_'+'ABCDEFGHIJKLMNO'*4
    titles.write_text(json.dumps({'schema_version':1,'titles':{'1':long_title}},ensure_ascii=False),encoding='utf-8')
    long_scene_name='scene_'+'long_filename_'*6+'.json'
    (tmp_path/'out/scene'/long_scene_name).write_text((tmp_path/'out/scene/sample.json').read_text(encoding='utf-8'),encoding='utf-8')
    long_folder='very_long_folder_name_'*5
    folder=tmp_path/'assets/image'/long_folder;folder.mkdir(parents=True)
    bridge=NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as driver:
            browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':viewport,'height':840})
                errors=[];page.on('pageerror',lambda exc:errors.append(str(exc)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')

                def assert_explorer(label):
                    panel=page.locator('.file-panel')
                    measured=panel.evaluate('''element => {
                        const rect=element.getBoundingClientRect();
                        const list=element.querySelector('#file-list');
                        const listRect=list.getBoundingClientRect();
                        return {width:rect.width, panelRight:rect.right,
                                listLeft:listRect.left,listRight:listRect.right,
                                scrollWidth:list.scrollWidth,clientWidth:list.clientWidth,
                                grid:getComputedStyle(element.parentElement).gridTemplateColumns};
                    }''')
                    assert measured['width']==pytest.approx(expected,abs=1), (label,measured)
                    assert measured['listRight']<=measured['panelRight']+1,(label,measured)
                    assert measured['scrollWidth']<=measured['clientWidth']+1,(label,measured)

                page.locator('[data-route=scene]').click()
                page.locator('[data-file="out/scene/sample.json"]').wait_for(timeout=10000)
                assert_explorer('scene list')
                page.locator('#file-filter').fill(long_scene_name[:-5]);assert_explorer('scene filter')
                item=page.locator(f'[data-file="out/scene/{long_scene_name}"]')
                assert item.get_attribute('title')==f'out/scene/{long_scene_name}'
                page.locator('#file-filter').fill('')
                page.locator('[data-file="out/scene/sample.json"]').click()
                page.locator('#scene-edit').wait_for(timeout=10000)
                assert_explorer('scene open')

                page.locator('[data-route=quest]').click()
                page.locator('.quest-file-open').first.wait_for(timeout=10000)
                assert_explorer('quest list')
                title=page.locator('.quest-file-open').first
                assert long_title in title.get_attribute('title')
                assert title.locator('strong').evaluate('el => getComputedStyle(el).textOverflow')=='ellipsis'
                page.locator('.quest-file-open').first.click()
                page.locator('[data-action=doc-save]').wait_for(timeout=10000)
                assert_explorer('quest open')

                page.locator('[data-route=atlas]').click()
                page.locator('#file-list').wait_for(timeout=10000)
                assert_explorer('viewer root')
                page.locator('[data-folder="assets"]').count()  # May start at assets with no up entry
                page.locator('[data-folder="assets/image"]').click()
                page.locator(f'[data-folder="assets/image/{long_folder}"]').wait_for(timeout=10000)
                assert_explorer('viewer long folder')
                folder_button=page.locator(f'[data-folder="assets/image/{long_folder}"]')
                assert folder_button.get_attribute('title')==f'assets/image/{long_folder}'
                assert folder_button.evaluate('e=>getComputedStyle(e).textOverflow')=='ellipsis'
                assert not errors,errors
            finally:
                browser.close()
    finally:
        bridge._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(),reason='Chromium unavailable')
def test_scene_directory_modal_does_not_expand_with_long_paths(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    fixture(tmp_path)
    target=tmp_path/'assets/image';target.mkdir(parents=True)
    for i in range(150):
        (target/(f'{i:02d}-'+'very_long_directory_name_'*6)).mkdir()
    bridge=NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as driver:
            browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1200,'height':800})
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=scene]').click()
                page.locator('[data-file="out/scene/sample.json"]').click()
                page.locator('#scene-edit').wait_for(timeout=10000)
                page.locator('[data-action=scene-add]').click()
                page.locator('[data-open-dir="assets/image"]').click()
                from playwright.sync_api import expect
                expect(page.locator('.scene-folder-list button')).to_have_count(150,timeout=10000)
                measured=page.locator('.scene-folder-list').evaluate('''element=>{
                  const outer=element.getBoundingClientRect();
                  const buttons=[...element.querySelectorAll('button')].map(e=>e.getBoundingClientRect());
                  const container=element.closest('.scene-folder-browser').getBoundingClientRect();
                  return {outerWidth:outer.width,containerWidth:container.width,
                   maxButtonRight:Math.max(...buttons.map(e=>e.right)),outerRight:outer.right,
                   outerScrollWidth:element.scrollWidth,outerClientWidth:element.clientWidth};
                }''')
                assert measured['outerWidth']<=measured['containerWidth'],measured
                assert measured['maxButtonRight']<=measured['outerRight']+1,measured
                assert measured['outerScrollWidth']<=measured['outerClientWidth']+1,measured
                assert page.locator('.scene-folder-list button').first.get_attribute('title').startswith('assets/image/')
                folders=page.locator('.scene-folder-list')
                buttons=folders.locator('button')
                for width,height in ((1200,800),(760,550)):
                    page.set_viewport_size({'width':width,'height':height})
                    assert folders.evaluate('el=>el.scrollHeight>el.clientHeight>0')
                    assert buttons.first.bounding_box()['height']>=25
                    assert buttons.last.bounding_box()['height']==pytest.approx(buttons.first.bounding_box()['height'],abs=1)
                    folders.evaluate('el=>el.scrollTop=el.scrollHeight')
                    expect(buttons.last).to_be_in_viewport()

            finally:
                browser.close()
    finally:
        bridge._close()
