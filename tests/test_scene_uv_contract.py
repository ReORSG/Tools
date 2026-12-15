"""Numeric UV acceptance tests with independent pixel-fixture expectations.

The numeric rules are taken from the supplied scene_ui_editor.pyw. Tests use
synthetic image dimensions, not unprovided game assets.
"""
from __future__ import annotations

from browser_support import chromium_path

import copy
import json
import math
import re
import shutil
from pathlib import Path

import pytest
from PIL import Image

from server.native_bridge import NativeBridge
from server.scene_uv import uv_action, uv_json_to_rect, uv_rect_to_json, validate_uv_rect
from server.native_html import build_html
from support import fixture


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.parametrize(('size', 'rect'), [
    ((120, 60), (18, 6, 67, 49)),
    ((101, 79), (1, 1, 1, 1)),
    ((101, 79), (0, 0, 101, 79)),
    ((256, 128), (63, 47, 117, 36)),
    ((4096, 2048), (245, 154, 1240, 1111)),
    ((8192, 4096), (3500, 3000, 9, 3)),
])
def test_source_uv_pixel_contract(size, rect):
    uv = uv_rect_to_json(rect, size)
    assert set(uv) == {'u0', 'v0', 'u1', 'v1'}
    assert uv == {'u0': round(rect[0]/size[0], 10), 'v0': round(rect[1]/size[1], 10),
                  'u1': round((rect[0]+rect[2])/size[0], 10),
                  'v1': round((rect[1]+rect[3])/size[1], 10)}
    assert uv_json_to_rect(uv, size) == rect


@pytest.mark.unit
@pytest.mark.compatibility
def test_source_uv_corner_cases():
    assert uv_json_to_rect({'u0': '0.0625', 'v0': 0.1875, 'u1': 0.3125, 'v1': 0.4375},
                          (8, 8)) == (0, 2, 2, 2)
    with pytest.raises(ValueError):
        validate_uv_rect((0, 0, 0, 10), (100, 100))
    with pytest.raises(ValueError):
        validate_uv_rect((0.1, 0, 10, 10), (100, 100))
    with pytest.raises(ValueError):
        uv_json_to_rect({'u0': 0.1001, 'v0': 0, 'u1': 0.1002, 'v1': 1}, (100, 100))
    with pytest.raises(ValueError):
        uv_json_to_rect({'u0': 0, 'v0': 0, 'u1': float('nan'), 'v1': 1}, (100, 100))
    with pytest.raises(ValueError):
        uv_json_to_rect({'u0': True, 'v0': 0, 'u1': 1, 'v1': 1}, (100, 100))
    with pytest.raises(ValueError):
        uv_json_to_rect({'u0': 0, 'v0': 0, 'u1': 1, 'v1': 1, 'surprise': 0}, (100, 100))


@pytest.mark.integration
@pytest.mark.compatibility
def test_native_uv_endpoint_and_source_pixels(tmp_path):
    fixture(tmp_path)
    bridge = NativeBridge(tmp_path)
    loaded = bridge.request('/api/scene/uv', {
        'action':'load', 'file':'./assets/ui.png',
        'uv': {'u0':0, 'v0':0, 'u1':0.5, 'v1':1}})
    assert loaded['ok'], loaded
    assert loaded['data']['width'] == 120 and loaded['data']['height'] == 60
    assert loaded['data']['rect'] == {'x':0,'y':0,'w':60,'h':60}
    assert loaded['data']['image'].startswith('data:image/png;base64,')
    response = bridge.request('/api/scene/uv', {
        'action':'from_pixels', 'file':'./assets/ui.png',
        'rect': {'x':80,'y':10,'w':20,'h':30}})
    assert response['ok'], response
    assert response['data']['uv'] == {'u0':round(80/120,10),'v0':round(10/60,10),
                                      'u1':round(100/120,10),'v1':round(40/60,10)}
    back = bridge.request('/api/scene/uv', {
        'action':'from_uv','file':'./assets/ui.png', 'uv':response['data']['uv']})
    assert back['data']['rect'] == {'x':80,'y':10,'w':20,'h':30}
    for path in ('../other.png','./out/scene/file.png','./assets/../out/f.png'):
        assert not bridge.request('/api/scene/uv', {'action':'load','file':path})['ok']
    assert not bridge.request('/api/scene/uv', {'action':'from_pixels','file':'./assets/ui.png',
                          'rect':{'x':80,'y':0,'w':70,'h':5}})['ok']
    bridge._close()


@pytest.mark.integration
@pytest.mark.compatibility
def test_scene_invalid_subpixel_uv_rejects_without_replacing_file(tmp_path):
    doc=fixture(tmp_path)
    bridge=NativeBridge(tmp_path)
    target=tmp_path/'out/scene/sample.json'
    before=target.read_bytes()
    bad=copy.deepcopy(doc)
    bad['assets']['ui']['button']['start']['state']['on push']['uv']={
        'u0':0.0001,'v0':0.1,'u1':0.0002,'v1':0.2}
    check=bridge.request('/api/document/validate', {'tool':'scene','data':bad})
    assert check['ok'] and not check['data']['valid'], check
    result=bridge.request('/api/document/save', {'tool':'scene','path':'out/scene/sample.json',
        'data':bad,'expected_sha256':None,'overwrite':True})
    assert not result['ok']
    assert target.read_bytes()==before
    bridge._close()


@pytest.mark.integration
@pytest.mark.compatibility
def test_scene_uv_raw_numeric_values_preserved_in_roundtrip(tmp_path):
    doc=fixture(tmp_path)
    b=NativeBridge(tmp_path)
    canonical=b.request('/api/scene/uv',{'action':'from_pixels','file':'./assets/ui.png',
        'rect':{'x':17,'y':13,'w':51,'h':19}})['data']['uv']
    doc['assets']['ui']['image']['left']['uv']=canonical
    original=b.request('/api/document/open',{'tool':'scene','path':'out/scene/sample.json'})['data']['sha256']
    saved=b.request('/api/document/save',{'tool':'scene','path':'out/scene/sample.json',
          'expected_sha256':original, 'data':doc,'overwrite':True})
    assert saved['ok'],saved
    loaded=b.request('/api/document/open',{'tool':'scene','path':'out/scene/sample.json'})
    assert loaded['ok']
    assert loaded['data']['data']['assets']['ui']['image']['left']['uv']==canonical
    b._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_scene_uv_drag_pixel_edit_and_state_saved(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    fixture(tmp_path)
    bridge=NativeBridge(tmp_path)
    with playwright.sync_playwright() as p:
        browser=p.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1500,'height':900})
            errors=[];network=[]
            page.on('pageerror',lambda err: errors.append(str(err)))
            page.on('request',lambda request: network.append(request.url))
            page.expose_binding('native_request',lambda src,path,data=None:bridge.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.locator('[data-pick="image/left"]').click()
            page.locator('[data-action=scene-source]').click()
            canvas=page.locator('#source-uv-canvas')
            expect(canvas).to_be_visible(timeout=10000)
            expect(page.locator('#source-pixel-w')).to_have_value('60')
            box=canvas.bounding_box()
            assert box, 'UV canvas is not laid out'
            start=(box['x']+box['width']*80/120, box['y']+box['height']*10/60)
            end=(box['x']+box['width']*104/120, box['y']+box['height']*39/60)
            page.mouse.move(*start)
            page.mouse.down();page.mouse.move(*end,steps=8);page.mouse.up()
            expect(page.locator('#source-pixel-x')).to_have_value('80')
            expect(page.locator('#source-pixel-w')).to_have_value('24')
            expect(page.locator('#source-pixel-h')).to_have_value('29')
            page.locator('#source-pixel-x').fill('75')
            page.locator('#source-pixel-apply').click()
            expect(page.locator('#source-u0')).to_have_value(str(round(75/120,10)))
            page.locator('#modal-host [data-action=submit]').click()
            page.locator('[data-action=doc-save]').click()
            page.wait_for_timeout(350)
            saved=json.loads((tmp_path/'out/scene/sample.json').read_text())
            assert saved['assets']['ui']['image']['left']['uv']=={
                'u0':round(75/120,10),'v0':round(10/60,10),
                'u1':round(99/120,10),'v1':round(39/60,10)}
            assert not errors, errors
            assert not network, network
        finally:
            browser.close()
    bridge._close()


@pytest.mark.integration
@pytest.mark.compatibility
def test_scene_nineslice_numeric_geometry_and_roundtrip(tmp_path):
    doc=fixture(tmp_path)
    bridge=NativeBridge(tmp_path)
    window=doc['assets']['ui']['window']['frame']
    window['size']={'width':220.5,'height':100}
    assert not bridge.request('/api/document/validate',{'tool':'scene','data':doc})['data']['valid']
    window['size']={'width':220,'height':100}
    window['slice']={'left':12,'right':12,'top':7,'bottom':7}
    assert not bridge.request('/api/document/validate',{'tool':'scene','data':doc})['data']['valid']
    window['slice']={'left':7,'right':7,'top':7,'bottom':7}
    check=bridge.request('/api/document/validate',{'tool':'scene','data':doc})
    assert check['data']['valid'],check
    window['sx']=0.02
    assert not bridge.request('/api/document/validate',{'tool':'scene','data':doc})['data']['valid']
    window['sx']=2
    assert bridge.request('/api/document/validate',{'tool':'scene','data':doc})['data']['valid']
    bridge._close()


@pytest.mark.integration
@pytest.mark.compatibility
def test_source_uv_preview_is_bounded_but_coordinates_are_original(tmp_path):
    root=tmp_path/'assets';root.mkdir()
    Image.new('RGB',(3200,2000),(70,90,120)).save(root/'large.png')
    result=uv_action(tmp_path,{'action':'load','file':'./assets/large.png',
        'uv':{'u0':0.25,'v0':0.1,'u1':0.75,'v1':0.9}})
    assert result['rect']=={'x':800,'y':200,'w':1600,'h':1600}
    assert result['width']==3200 and result['height']==2000
    assert result['preview_width']<result['width']
    assert result['preview_height']<result['height']


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_uv_two_button_states_and_exact_rotation(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    doc=fixture(tmp_path)
    # The original radian value must be preserved even while editing another field.
    original_rotation=0.123456789123
    doc['assets']['ui']['button']['start']['rotate']=original_rotation
    (tmp_path/'out/scene/sample.json').write_text(json.dumps(doc),encoding='utf-8')
    b=NativeBridge(tmp_path)
    with pw.sync_playwright() as p:
        browser=p.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1500,'height':900})
            errors=[]
            page.on('pageerror',lambda error:errors.append(str(error)))
            page.expose_binding('native_request',lambda src,path,data=None:b.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.locator('[data-pick="button/start"]').click()
            expect(page.locator('#scene-field-rotate')).to_have_value(str(original_rotation))
            page.locator('[data-action=scene-source]').click()
            expect(page.locator('#source-pixel-w')).to_have_value('60')
            page.locator('#source-pixel-x').fill('10')
            page.locator('#source-pixel-apply').click()
            expect(page.locator('#source-pixel-x')).to_have_value('10')
            page.locator('[data-source-state="on push"]').click()
            expect(page.locator('#source-pixel-x')).to_have_value('60')
            # Resize first so the new X still stays inside the source image.
            page.locator('#source-pixel-w').fill('50')
            page.locator('#source-pixel-apply').click()
            page.locator('#source-pixel-x').fill('70')
            page.locator('#source-pixel-apply').click()
            page.locator('#modal-host [data-action=submit]').click()
            expect(page.locator('.uv-dialog')).to_have_count(0)
            page.locator('[data-action=doc-save]').click()
            page.wait_for_timeout(350)
            saved=json.loads((tmp_path/'out/scene/sample.json').read_text())
            button=saved['assets']['ui']['button']['start']
            assert button['rotate']==original_rotation
            assert button['state']['idle']['uv']=={'u0':round(10/120,10),'v0':0,
                'u1':round(70/120,10),'v1':1}
            assert button['state']['on push']['uv']=={'u0':round(70/120,10),'v0':0,
                'u1':1,'v1':1}
            assert not errors, errors
        finally:browser.close()
    b._close()


# Additional source-picker and button-variant UI behaviors.
@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromium is not available')
def test_uv_editor_search_wheel_zoom_and_scene_files_preserved(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    fixture(tmp_path)
    folder=tmp_path/'assets'/'many'
    folder.mkdir()
    (folder/'empty').mkdir()
    for number in range(260):
        Image.new('RGB',(2,2),(number%256,0,1)).save(folder/f'dummy_{number:04}.png')
    bridge=NativeBridge(tmp_path)
    with pw.sync_playwright() as driver:
        browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1460,'height':920})
            failures=[]
            page.on('pageerror', lambda error: failures.append(str(error)))
            page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
            page.evaluate('window.pywebview={api:{request:(path,data)=>window.native_request(path,data)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.locator('[data-pick="image/left"]').click()
            before=page.evaluate('state.files.map(item => item.path)')
            page.locator('[data-action=scene-source]').click()
            expect(page.locator('#source-uv-canvas')).to_be_visible()
            # Directory navigation is authoritative and never modifies the assigned UV.
            browser_panel=page.locator('[data-browser="source-image"]')
            expect(page.locator('#source-image')).to_have_value('assets/ui.png')
            assert page.evaluate('state.files.map(item => item.path)')==before
            expect(page.locator('#source-image option[value="assets/many/dummy_0259.png"]')).to_have_count(0)
            browser_panel.locator('[data-open-dir="assets/many"]').click()
            expect(page.locator('#source-image option')).to_have_count(260)
            expect(page.locator('#source-image option[value="assets/ui.png"]')).to_have_count(0)
            page.locator('#source-image-filter').fill('dummy_0259.png')
            expect(page.locator('#source-image option')).to_have_count(1)
            expect(page.locator('#source-image option[value="assets/many/dummy_0259.png"]')).to_have_count(1)
            expect(page.locator('#source-image-selected')).to_contain_text('assets/ui.png')
            browser_panel.locator('[data-open-dir="assets/many/empty"]').click()
            expect(browser_panel.locator('[data-dir-count]')).to_contain_text('0素材')
            expect(page.locator('#source-image-selected')).to_contain_text('assets/ui.png')
            browser_panel.locator('[data-dir-up]').click()
            expect(page.locator('#source-image option')).to_have_count(260)
            browser_panel.locator('[data-dir-up]').click()
            expect(page.locator('#source-image')).to_have_value('assets/ui.png')
            page.locator('#source-image-filter').fill('ui.png')
            expect(page.locator('#source-image')).to_have_value('assets/ui.png')
            expect(page.locator('#source-pixel-x')).to_have_value('0')
            initial_width=page.locator('#source-uv-canvas').evaluate('(node)=>node.getBoundingClientRect().width')
            page.locator('#source-uv-zoom-in').click()
            expect(page.locator('#source-uv-zoom-label')).to_have_text('150%')
            assert page.locator('#source-uv-canvas').evaluate('(node)=>node.getBoundingClientRect().width')>initial_width
            page.locator('#source-uv-zoom-fit').click()
            expect(page.locator('#source-uv-zoom-label')).to_have_text('100%')
            page.locator('#source-pixel-x').hover()
            page.mouse.wheel(0,-120)
            expect(page.locator('#source-pixel-x')).to_have_value('1')
            expect(page.locator('#source-u0')).to_have_value(str(round(1/120,10)))
            page.locator('#modal-host [data-action=submit]').click()
            expect(page.locator('#source-uv-canvas')).to_have_count(0)
            page.locator('[data-action=doc-save]').click()
            expect(page.locator('[data-action=doc-save]')).to_be_disabled()
            saved=json.loads((tmp_path/'out/scene/sample.json').read_text(encoding='utf-8'))
            assert saved['assets']['ui']['image']['left']['uv']=={
                'u0':round(1/120,10),'v0':0,'u1':round(61/120,10),'v1':1}
            assert not failures, failures
        finally:
            browser.close()
            bridge._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromium is not available')
def test_uv_editor_state_copy_preserves_transforms_and_other_file(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    doc=fixture(tmp_path)
    # The two states may be stored in different image files.
    source=tmp_path/'assets'/ 'button_pressed.png'
    Image.new('RGBA',(240,80),(255,150,20,255)).save(source)
    doc['assets']['ui']['button']['start']['state']['on push']['file']='./assets/button_pressed.png'
    doc['assets']['ui']['button']['start']['state']['on push']['uv']={'u0':0,'v0':0,'u1':0.5,'v1':1}
    target=tmp_path/'out/scene/sample.json'
    target.write_text(json.dumps(doc),encoding='utf-8')
    bridge=NativeBridge(tmp_path)
    with pw.sync_playwright() as driver:
        browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1440,'height':900})
            failures=[]
            page.on('pageerror',lambda error:failures.append(str(error)))
            page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
            page.evaluate('window.pywebview={api:{request:(path,data)=>window.native_request(path,data)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.locator('[data-pick="button/start"]').click()
            page.locator('[data-action=scene-source]').click()
            expect(page.locator('#source-pixel-w')).to_have_value('60')
            # Adjust the first state, then copy normalized UV to the second state.
            page.locator('#source-pixel-x').fill('10')
            page.locator('#source-pixel-apply').click()
            expect(page.locator('#source-pixel-x')).to_have_value('10')
            page.locator('#source-state-copy').click()
            expect(page.locator('#source-variant')).to_have_value('on push')
            expect(page.locator('#source-image')).to_have_value('assets/button_pressed.png')
            expect(page.locator('#source-pixel-x')).to_have_value('20')
            expect(page.locator('#source-pixel-w')).to_have_value('120')
            # Alter the copy without changing the first state's values.
            page.locator('#source-pixel-h').fill('78')
            page.locator('#source-pixel-y').fill('2')
            page.locator('#source-pixel-apply').click()
            page.locator('[data-source-state="idle"]').click()
            expect(page.locator('#source-pixel-x')).to_have_value('10')
            expect(page.locator('#source-pixel-y')).to_have_value('0')
            page.locator('#modal-host [data-action=submit]').click()
            page.locator('[data-action=doc-save]').click()
            expect(page.locator('[data-action=doc-save]')).to_be_disabled()
            saved=json.loads(target.read_text(encoding='utf-8'))['assets']['ui']['button']['start']
            assert saved['state']['idle']['file']=='./assets/ui.png'
            assert saved['state']['on push']['file']=='./assets/button_pressed.png'
            assert saved['state']['idle']['uv']=={'u0':round(10/120,10),'v0':0,'u1':round(70/120,10),'v1':1}
            assert saved['state']['on push']['uv']=={'u0':round(20/240,10),'v0':round(2/80,10),
                'u1':round(140/240,10),'v1':1}
            assert saved['px']==doc['assets']['ui']['button']['start']['px']
            assert saved['rotate']==doc['assets']['ui']['button']['start']['rotate']
            assert not failures, failures
        finally:
            browser.close()
            bridge._close()

@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromium is not available')
def test_uv_missing_source_is_not_silently_replaced_and_can_be_reselected(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    doc=fixture(tmp_path)
    doc['assets']['ui']['image']['left']['file']='./assets/deleted_texture.png'
    target=tmp_path/'out/scene/sample.json'
    target.write_text(json.dumps(doc),encoding='utf-8')
    bridge=NativeBridge(tmp_path)
    with pw.sync_playwright() as driver:
        browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1400,'height':900})
            errors=[]
            page.on('pageerror',lambda error:errors.append(str(error)))
            page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
            page.evaluate('window.pywebview={api:{request:(path,data)=>window.native_request(path,data)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.locator('[data-pick="image/left"]').click()
            page.locator('[data-action=scene-source]').click()
            expect(page.locator('#source-image')).to_have_value('assets/deleted_texture.png')
            expect(page.locator('#source-modal-error')).to_contain_text('')
            page.locator('#source-image-filter').fill('ui.png')
            page.locator('#source-image').select_option('assets/ui.png')
            expect(page.locator('#source-pixel-w')).to_have_value('60')
            page.locator('#modal-host [data-action=submit]').click()
            page.locator('[data-action=doc-save]').click()
            expect(page.locator('[data-action=doc-save]')).to_be_disabled()
            assert json.loads(target.read_text(encoding='utf-8'))['assets']['ui']['image']['left']['file']=='./assets/ui.png'
            assert not errors, errors
        finally:
            browser.close()
            bridge._close()


@pytest.mark.integration
@pytest.mark.compatibility
def test_scene_three_slice_numeric_geometry_and_roundtrip(tmp_path):
    doc=fixture(tmp_path)
    bridge=NativeBridge(tmp_path)
    window=doc['assets']['ui']['window']['frame']
    window['slice_mode']='horizontal'
    window['slice']={'left':7,'right':7,'top':1,'bottom':0}
    assert not bridge.request('/api/document/validate',{'tool':'scene','data':doc})['data']['valid']
    window['slice']={'left':7,'right':7,'top':0,'bottom':0}
    assert bridge.request('/api/document/validate',{'tool':'scene','data':doc})['data']['valid']
    window['slice_mode']='vertical'
    window['slice']={'left':0,'right':0,'top':7,'bottom':7}
    assert bridge.request('/api/document/validate',{'tool':'scene','data':doc})['data']['valid']
    window['slice']={'left':1,'right':0,'top':7,'bottom':7}
    assert not bridge.request('/api/document/validate',{'tool':'scene','data':doc})['data']['valid']
    bridge._close()
