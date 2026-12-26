"""Regression coverage for scene layers, scroll interaction and cached animation frames."""
from __future__ import annotations

from browser_support import chromium_path

import base64
import io
import json
import shutil
import time
from pathlib import Path

import pytest
from PIL import Image

from server.native_bridge import NativeBridge
from server.native_html import build_html
from server.scene_render import scene_image
from support import fixture


@pytest.mark.integration
def test_async_animation_sheet_preserves_frames_and_allows_other_operations(tmp_path):
    fixture(tmp_path)
    source = Path(__file__).parent / 'fixtures/motion'
    dest = tmp_path / 'assets/motion'
    dest.mkdir(parents=True)
    for name in ('synthetic.ExportJson', 'synthetic.plist', 'synthetic.png'):
        shutil.copyfile(source / name, dest / name)
    entry = {'file': './assets/motion/synthetic.ExportJson', 'key': 'attack_in'}
    bridge = NativeBridge(tmp_path)
    try:
        request = {'entry': entry, 'start': 0, 'count': 8}
        first = bridge.request('/api/scene/animation-sheet', request)
        assert first['ok'] and first['data']['pending']
        # The rendering worker must not hold the editor's request lock.
        started = time.monotonic()
        assert bridge.request('/api/health')['ok']
        assert time.monotonic() - started < 1.0
        for _ in range(100):
            response = bridge.request('/api/scene/animation-sheet', request)
            assert response['ok'], response
            if not response['data']['pending']:
                break
            time.sleep(.05)
        else:
            pytest.fail('Animation sheet worker did not complete')
        sheet = response['data']
        assert sheet['count'] == 8 and sheet['columns'] == 4
        assert sheet['start'] == 0 and sheet['bounds']
        assert sheet['width'] > 0 and sheet['height'] > 0
        with Image.open(io.BytesIO(base64.b64decode(sheet['image'].split(',', 1)[1]))) as decoded:
            atlas = decoded.copy()
        assert atlas.size == (sheet['tile_width'] * 4, sheet['tile_height'] * 2)
        # Decode every tile and compare the RGBA pixels with the independent
        # native per-frame renderer. The sheet may not reduce image quality.
        for frame in range(sheet['count']):
            rendered = scene_image(tmp_path, 'animation', entry, frame=frame,
                                   require_native=True)
            with Image.open(io.BytesIO(base64.b64decode(rendered['image'].split(',', 1)[1]))) as decoded:
                original = decoded.convert('RGBA')
            assert original.size == (sheet['tile_width'], sheet['tile_height'])
            x = (frame % sheet['columns']) * sheet['tile_width']
            y = (frame // sheet['columns']) * sheet['tile_height']
            assert atlas.crop((x, y, x + sheet['tile_width'], y + sheet['tile_height'])).tobytes() == original.tobytes(), frame
        assert bridge.request('/api/scene/animation-sheet', request)['data']['pending'] is False
        assert not bridge.request('/api/scene/animation-sheet', {**request, 'count': 13})['ok']
        assert not bridge.request('/api/scene/animation-sheet', {**request, 'entry': {'file': '../outside.ExportJson', 'key': 'attack_in'}})['ok']
    finally:
        bridge._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_scene_group_hierarchy_preview_sync_and_full_directory_list(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect

    doc = fixture(tmp_path)
    for index in range(14):
        directory = tmp_path / 'assets' / f'folder_{index:02d}'
        directory.mkdir()
        Image.new('RGBA', (12, 12), (index * 10, 90, 120, 255)).save(directory / 'sample.png')
    doc['assets']['ui']['image']['left'].update(px=0, py=0, rotate=0, sx=2, sy=2)
    doc['assets']['ui']['toggle button']['switch'].update(px=300, py=150, events=[{'type': 'hide', 'target': 'ui.image.left'}])
    doc['scroll_groups'] = {'scroll_1': {'px': 0, 'py': 0, 'width': 100, 'height': 40,
                                         'scroll_x': False, 'scroll_y': True,
                                         'members': ['ui.image.left']}}
    (tmp_path / 'out/scene/sample.json').write_text(json.dumps(doc), encoding='utf-8')
    bridge = NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as pw:
            browser = pw.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width': 1600, 'height': 1100})
                errors = []
                page.on('pageerror', lambda e: errors.append(str(e)))
                page.expose_binding('native_request', lambda source, path, data=None: bridge.request(path, data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(), wait_until='domcontentloaded')
                page.locator('[data-route=scene]').click()
                page.locator('[data-file="out/scene/sample.json"]').click()
                expect(page.locator('[data-scroll-expand="scroll_1"]')).to_be_visible()
                page.locator('[data-scroll-expand="scroll_1"]').click()
                expect(page.locator('#scene-layers .scene-layer-child [data-pick="image/left"]')).to_be_visible()
                assert page.evaluate('SceneStudio.previewOrder()') == doc['asset_order']
                # Scroll wheel points inside the clipping area, not at the window.
                rect = page.locator('#scene-preview').bounding_box()
                page.mouse.move(rect['x'] + rect['width'] / 2, rect['y'] + rect['height'] / 2)
                page.mouse.wheel(0, -150)
                page.wait_for_function('() => SceneStudio.previewState().scroll.scroll_1?.y>0')
                before = page.evaluate('SceneStudio.previewState().scroll.scroll_1.y')
                page.mouse.wheel(0, 120)
                page.wait_for_function('(before) => SceneStudio.previewState().scroll.scroll_1.y < before', arg=before)
                after = page.evaluate('SceneStudio.previewState().scroll.scroll_1.y')
                page.mouse.down()
                page.mouse.move(rect['x'] + rect['width'] / 2,
                                rect['y'] + rect['height'] / 2 + 25, steps=6)
                page.mouse.up()
                assert page.evaluate('SceneStudio.previewState().scroll.scroll_1.y') == after
                # Toggle button is outside the viewport. Switching it ON hides left.
                x = rect['x'] + (640 + 300) * rect['width'] / 1280
                y = rect['y'] + (360 - 150) * rect['height'] / 720
                page.mouse.click(x, y)
                page.wait_for_function('() => !SceneStudio.previewState().visible.includes("ui.image.left")')
                page.locator('#scene-preview-apply').click()
                expect(page.locator('[data-eye="image/left"]')).to_have_text('非表示')
                # Transient editor masking must not alter saved JSON or new edit history.
                assert page.evaluate('state.doc.data.assets.ui.image.left.file') == './assets/ui.png'
                page.locator('#scene-sync-preview').check()
                expect(page.locator('#scene-sync-preview')).to_be_checked()
                # Directory browser must present all immediate children, without a 3-row cap.
                page.locator('[data-action=scene-add]').click()
                expect(page.locator('[data-open-dir^="assets/folder_"]')).to_have_count(14)
                assert page.evaluate('getComputedStyle(document.querySelector(".scene-folder-list")).maxHeight') != '96px'
                page.locator('[data-open-dir="assets/folder_12"]').click()
                expect(page.locator('#new-file')).to_have_value('assets/folder_12/sample.png')
                assert not errors, errors
            finally:
                browser.close()
    finally:
        bridge._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_animation_sheet_playback_and_busy_status(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect

    doc = fixture(tmp_path)
    source = Path(__file__).parent / 'fixtures/motion'
    dest = tmp_path / 'assets/motion'
    dest.mkdir(parents=True)
    for name in ('synthetic.ExportJson', 'synthetic.plist', 'synthetic.png'):
        shutil.copyfile(source / name, dest / name)
    doc['assets']['animation'] = {
        'anim': {'file': './assets/motion/synthetic.ExportJson', 'key': 'attack_in',
                 'px': 0, 'py': 0, 'sx': 1, 'sy': 1, 'rotate': 0}}
    doc['asset_order'].append('animation.anim')
    (tmp_path / 'out/scene/sample.json').write_text(json.dumps(doc), encoding='utf-8')
    bridge = NativeBridge(tmp_path)
    paths = []
    try:
        with playwright.sync_playwright() as pw:
            browser = pw.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width': 1600, 'height': 1000})
                errors = []
                page.on('pageerror', lambda e: errors.append(str(e)))
                page.expose_binding('native_request', lambda source, path, data=None: (paths.append((path, data)), bridge.request(path, data))[1])
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(), wait_until='domcontentloaded')
                page.locator('[data-route=scene]').click()
                page.locator('[data-file="out/scene/sample.json"]').click()
                expect(page.locator('#scene-preview')).to_be_visible()
                page.wait_for_function('() => SceneStudio.previewState().animationFrame > 2')
                page.wait_for_function('() => document.querySelector("#scene-render-status")?.textContent === ""', timeout=15000)
                assert any(path == '/api/scene/animation-sheet' for path, _ in paths)
                assert not any(path == '/api/scene/image' and data.get('group') == 'animation'
                               for path, data in paths if isinstance(data, dict))
                # A delayed unrelated request produces an explicit indicator.
                page.evaluate('''() => {
                    const original=window.pywebview.api.request;
                    window.pywebview.api.request=async (p,d)=>{if(p==='/api/health')await new Promise(resolve=>setTimeout(resolve,1100));return original(p,d)};
                    window.__busyPromise=api('/api/health');
                }''')
                expect(page.locator('#operation-status')).to_be_visible(timeout=3000)
                expect(page.locator('#operation-label')).to_contain_text('読み込み・処理中')
                page.evaluate('() => window.__busyPromise')
                expect(page.locator('#operation-status')).to_be_hidden(timeout=3000)
                assert not errors, errors
            finally:
                browser.close()
    finally:
        bridge._close()

@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_uv_variant_can_switch_before_previous_image_finishes_loading(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect

    fixture(tmp_path)
    bridge = NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as pw:
            browser = pw.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width': 1500, 'height': 970})
                failures = []
                page.on('pageerror', lambda error: failures.append(str(error)))
                page.expose_binding('native_request', lambda source, path, data=None: bridge.request(path, data))
                page.evaluate('''() => {
                    window.pywebview={api:{request:async (path,data)=>{
                        if(path==='/api/scene/uv' && data?.action==='load'){
                            await new Promise(resolve=>setTimeout(resolve,300));
                        }
                        return window.native_request(path,data);
                    }}};
                }''')
                page.set_content(build_html(), wait_until='domcontentloaded')
                page.locator('[data-route=scene]').click()
                page.locator('[data-file="out/scene/sample.json"]').click()
                page.locator('[data-pick="button/start"]').click()
                page.locator('[data-action=scene-source]').click()
                # Switching before load finishes must not silently cancel selection.
                page.locator('[data-source-state="on push"]').click()
                expect(page.locator('#source-variant')).to_have_value('on push')
                expect(page.locator('#source-u0')).to_have_value('0.5', timeout=5000)
                assert not failures, failures
            finally:
                browser.close()
    finally:
        bridge._close()
