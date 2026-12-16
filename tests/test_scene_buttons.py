"""Pixel, save and browser coverage for repeat and press-scale normal buttons."""
from __future__ import annotations

import copy
import json
import shutil
from pathlib import Path

import pytest
from PIL import Image

from browser_support import chromium_path
from server import bridge
from server.native_bridge import NativeBridge
from server.native_html import build_html
from server.scene_buttons import compose_repeat, repeat_geometry
from server.scene_render import scene_image
from server.scene_uv import document_uv_errors
from support import fixture, unpack_image

EDGE_A = (220, 30, 10, 255)
EDGE_B = (180, 90, 20, 120)
TILE_A = (10, 210, 70, 255)
TILE_B = (10, 90, 230, 140)


def make_materials(root):
    edge = Image.new('RGBA', (6, 12), EDGE_A)
    for x in range(3, 6):
        for y in range(12):
            edge.putpixel((x, y), EDGE_B)
    tile = Image.new('RGBA', (4, 12), TILE_A)
    for x in range(2, 4):
        for y in range(12):
            tile.putpixel((x, y), TILE_B)
    edge.save(root / 'assets/edge.png')
    tile.save(root / 'assets/tile.png')
    Image.new('RGBA', (6, 12), (230, 80, 210, 255)).save(root / 'assets/pressed.png')
    return edge, tile


def repeat_button(root):
    doc = fixture(root)
    make_materials(root)
    record = doc['assets']['ui']['button']['start']
    record.update(repeat_width=23, px=0, py=0, sx=2, sy=2, rotate=0)
    record['state'] = {
        'idle': {'file': './assets/edge.png', 'repeat': {'file': './assets/tile.png'}},
        'on push': {'file': './assets/pressed.png', 'repeat': {'file': './assets/tile.png'}},
    }
    return doc, record


@pytest.mark.unit
@pytest.mark.parametrize('width', [13, 14, 16, 23, 8192])
def test_repeat_exact_mirrored_edges_and_native_pixels(tmp_path, width):
    (tmp_path / 'assets').mkdir()
    edge, tile = make_materials(tmp_path)
    result = compose_repeat(edge, tile, width)
    assert result.size == (width, 12)
    middle = width - 12
    # Independent pixel oracle, including partial final repeat and transparent pixels.
    for x in range(width):
        expected = (edge.getpixel((x, 0)) if x < 6 else
                    tile.getpixel(((x - 6) % 4, 0)) if x < 6 + middle else
                    edge.getpixel((width - 1 - x, 0)))
        assert result.getpixel((x, 0)) == expected


@pytest.mark.unit
@pytest.mark.parametrize('width,height', [(12, 12), (8193, 12), (True, 12), (20, 11), (8192, 8192)])
def test_repeat_rejects_invalid_geometry(width, height):
    with pytest.raises(ValueError):
        repeat_geometry((6, height), (4, 12 if height != 8192 else 8192), width)


@pytest.mark.integration
def test_repeat_uv_sources_image_switch_and_scale(tmp_path):
    doc, button = repeat_button(tmp_path)
    assert not [x for x in bridge.validate_scene(doc) if x['severity'] == 'error']
    assert document_uv_errors(tmp_path, doc) == []
    normal = unpack_image(scene_image(tmp_path, 'button', button))
    pushed = unpack_image(scene_image(tmp_path, 'button', button, 'active'))
    assert normal.getpixel((0, 0)) == EDGE_A
    assert pushed.getpixel((0, 0)) == (230, 80, 210, 255)
    assert normal.getpixel((22, 0)) == EDGE_A
    assert normal.getpixel((16, 0)) == TILE_B
    button['press_scale'] = .8
    assert unpack_image(scene_image(tmp_path, 'button', button, 'active')).tobytes() == normal.tobytes()
    # UV selection of both parts from one shared atlas image yields same pixels.
    with Image.open(tmp_path / 'assets/edge.png') as edge, Image.open(tmp_path / 'assets/tile.png') as tile:
        sheet = Image.new('RGBA', (10, 12)); sheet.paste(edge, (0, 0)); sheet.paste(tile, (6, 0)); sheet.save(tmp_path / 'assets/parts.png')
    button['state']['idle'] = {'file': './assets/parts.png', 'uv': {'u0':0,'v0':0,'u1':.6,'v1':1}, 'repeat': {'file': './assets/parts.png', 'uv': {'u0':.6,'v0':0,'u1':1,'v1':1}}}
    assert unpack_image(scene_image(tmp_path, 'button', button)).tobytes() == normal.tobytes()
    assert document_uv_errors(tmp_path, doc) == []


@pytest.mark.integration
def test_repeat_plist_sources(tmp_path):
    doc, button = repeat_button(tmp_path)
    source_dir = Path(__file__).parent / 'fixtures' / 'motion'
    for name in ('synthetic.plist', 'synthetic.png'):
        shutil.copyfile(source_dir / name, tmp_path / 'assets' / name)
    part = {'source': {'type':'plist_sprite','plist':'./assets/synthetic.plist','sprite':'synthetic_body.png','texture':'external'}}
    sprite = unpack_image(scene_image(tmp_path,'image',part))
    button['repeat_width'] = sprite.width * 2 + 3
    button['state'] = {key:{**part,'repeat':copy.deepcopy(part)} for key in ('idle','on push')}
    button['press_scale'] = .9
    assert document_uv_errors(tmp_path, doc) == []
    composite = unpack_image(scene_image(tmp_path,'button',button))
    assert composite.size == (button['repeat_width'], sprite.height)
    assert composite.crop((0,0,sprite.width,sprite.height)).tobytes()==sprite.tobytes()
    assert composite.getpixel((composite.width-1,0))==sprite.getpixel((0,0))


@pytest.mark.integration
@pytest.mark.parametrize('invalid', ['missing', 'short', 'path', 'height', 'scale', 'bool', 'nested', 'scale_missing_asset'])
def test_repeat_save_validation_leaves_original_unchanged(tmp_path, invalid):
    doc, button = repeat_button(tmp_path)
    original = (tmp_path / 'out/scene/sample.json').read_bytes()
    if invalid == 'missing': del button['state']['idle']['repeat']
    if invalid == 'short': button['repeat_width'] = 12
    if invalid == 'path': button['state']['idle']['repeat']['file'] = './assets/../out/scene/sample.json'
    if invalid == 'height': button['state']['idle']['repeat']['file'] = './assets/window.png'
    if invalid == 'scale': button['press_scale'] = 1.1
    if invalid == 'bool': button['press_scale'] = True
    if invalid == 'scale_missing_asset':
        del button['repeat_width']
        for part in button['state'].values(): del part['repeat']
        button['press_scale'] = .9
        button['state']['idle']['file'] = './assets/missing.png'
    if invalid == 'nested':
        child = copy.deepcopy(button); child['repeat_width'] = 2
        doc['assets']['ui']['toggle button']['switch']['events'] = [{'type': 'show', 'asset': {'group': 'button', 'name': 'child', 'data': child}}]
    native = NativeBridge(tmp_path)
    try:
        opened = native.request('/api/document/open', {'tool':'scene','path':'out/scene/sample.json'})
        checked = native.request('/api/document/validate', {'tool':'scene','data':doc})
        assert checked['ok'] and not checked['data']['valid'], checked
        save = native.request('/api/document/save', {'tool':'scene','path':'out/scene/sample.json','data':doc,'expected_sha256':opened['data']['sha256'],'overwrite':True})
        assert not save['ok'], save
        assert (tmp_path / 'out/scene/sample.json').read_bytes() == original
    finally:
        native._close()


@pytest.mark.integration
def test_repeat_roundtrip_legacy_unchanged(tmp_path):
    doc, button = repeat_button(tmp_path)
    button['press_scale'] = .9
    native = NativeBridge(tmp_path)
    path = 'out/scene/sample.json'
    try:
        opened = native.request('/api/document/open', {'tool':'scene','path':path})
        saved = native.request('/api/document/save', {'tool':'scene','path':path,'data':doc,'expected_sha256':opened['data']['sha256'],'overwrite':True})
        assert saved['ok'], saved
        reread = native.request('/api/document/open', {'tool':'scene','path':path})
        assert reread['ok'] and reread['data']['data'] == doc
        assert reread['data']['findings'] == []
        assert not (tmp_path / 'out/assets').exists()
        legacy = opened['data']['data']['assets']['ui']['button']['start']
        assert 'repeat_width' not in legacy and 'press_scale' not in legacy
        assert unpack_image(scene_image(tmp_path,'button',legacy,'active')).getpixel((0,0)) == (230,60,60,255)
    finally:
        native._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_edit_repeat_and_press_scale(tmp_path):
    pw = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    doc = fixture(tmp_path); make_materials(tmp_path)
    button = doc['assets']['ui']['button']['start']
    button.update(px=0, py=0, sx=2, sy=2, rotate=0, transition={'mode':'normal','scene':'game'})
    doc['assets']['background'] = {}
    doc['scroll_groups'] = {'button_viewport': {'px':0, 'py':0, 'width':250, 'height':100,
        'scroll_x':False, 'scroll_y':True, 'members':['ui.button.start']}}
    (tmp_path/'out/scene/sample.json').write_text(json.dumps(doc), encoding='utf-8')
    native = NativeBridge(tmp_path)
    try:
        with pw.sync_playwright() as driver:
            browser = driver.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width':1600,'height':1000})
                errors=[]; page.on('pageerror',lambda err:errors.append(str(err)))
                page.expose_binding('native_request',lambda source,path,data=None:native.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=scene]').click()
                page.locator('[data-file="out/scene/sample.json"]').click()
                page.locator('[data-pick="button/start"]').click()
                page.locator('[data-action=scene-source]').click()
                expect(page.locator('#source-pixel-w')).to_have_value('60')
                page.locator('#source-button-layout').select_option('repeat')
                expect(page.locator('#source-variant option')).to_have_count(4)
                page.locator('#source-button-width').fill('101')
                page.locator('#source-image').select_option('assets/edge.png')
                expect(page.locator('#source-image-size')).to_contain_text('6 × 12')
                page.locator('#source-uv-reset').click()
                expect(page.locator('#source-pixel-w')).to_have_value('6')
                page.locator('[data-source-part="idle:repeat"]').click()
                expect(page.locator('#source-image-size')).to_contain_text('120 × 60')
                page.locator('#source-image').select_option('assets/tile.png')
                expect(page.locator('#source-image-size')).to_contain_text('4 × 12')
                page.locator('#source-uv-reset').click()
                expect(page.locator('#source-pixel-w')).to_have_value('4')
                page.locator('#source-button-press').select_option('scale')
                expect(page.locator('#source-button-states')).to_be_hidden()
                expect(page.locator('#source-button-copy')).to_be_hidden()
                expect(page.locator('#source-variant option')).to_have_count(2)
                expect(page.locator('#source-button-scale')).to_have_value('90')
                page.locator('#source-button-scale').fill('80')
                # Preview updates automatically without pressing the refresh button.
                expect(page.locator('#source-button-preview-size')).to_contain_text('80.8 × 9.6px')
                # Invalid width is rejected without committing a draft.
                page.locator('#source-button-width').fill('12')
                page.locator('#modal-host [data-action=submit]').click()
                expect(page.locator('#source-button-error')).to_contain_text('13px以上')
                assert not page.evaluate("Object.hasOwn(state.doc.data.assets.ui.button.start,'repeat_width')")
                page.locator('#source-button-width').fill('101')
                page.locator('#modal-host [data-action=submit]').click()
                expect(page.locator('.uv-dialog')).to_have_count(0)
                expect(page.locator('#scene-inspector')).to_contain_text('101px')
                # The edge pixel is present at x=733 normally, but outside the scaled image.
                pixel = "([x,y])=>Array.from(document.querySelector('#scene-preview').getContext('2d').getImageData(x,y,1,1).data)"
                page.wait_for_function("()=>document.querySelector('#scene-preview').getContext('2d').getImageData(736,360,1,1).data[0]===220")
                canvas = page.locator('#scene-preview').bounding_box()
                x = canvas['x'] + canvas['width']*736/1280
                y = canvas['y'] + canvas['height']/2
                page.mouse.move(x,y); page.mouse.down()
                page.wait_for_function("()=>document.querySelector('#scene-preview').getContext('2d').getImageData(736,360,1,1).data[0]===26")
                assert page.evaluate(pixel,[640,360])[1] > 50
                # Release within normal hit area, outside reduced pixels: event still fires.
                page.mouse.up()
                page.wait_for_function("()=>document.querySelector('#scene-preview').getContext('2d').getImageData(736,360,1,1).data[0]===220")
                expect(page.locator('body')).to_contain_text('シーン遷移')
                transition_count=page.evaluate("notificationHistory.filter(x=>x.message.startsWith('シーン遷移：')).length")
                # Leaving the normal hit area immediately restores the image;
                # re-entry must not reactivate the press.
                page.mouse.move(x,y); page.mouse.down()
                page.wait_for_function("()=>document.querySelector('#scene-preview').getContext('2d').getImageData(736,360,1,1).data[0]===26")
                page.mouse.move(canvas['x']+canvas['width']*800/1280,y)
                page.wait_for_function("()=>document.querySelector('#scene-preview').getContext('2d').getImageData(736,360,1,1).data[0]===220")
                page.mouse.move(x,y); page.mouse.up()
                assert page.evaluate(pixel,[736,360])[0]==220
                assert page.evaluate("notificationHistory.filter(x=>x.message.startsWith('シーン遷移：')).length")==transition_count
                # A wheel gesture consumes the press even when the group is already at its scroll limit.
                page.mouse.down()
                page.wait_for_function("()=>document.querySelector('#scene-preview').getContext('2d').getImageData(736,360,1,1).data[0]===26")
                page.mouse.wheel(0,120)
                page.wait_for_function("()=>document.querySelector('#scene-preview').getContext('2d').getImageData(736,360,1,1).data[0]===220")
                page.mouse.up()
                assert page.evaluate("notificationHistory.filter(x=>x.message.startsWith('シーン遷移：')).length")==transition_count
                page.locator('#scene-preview').evaluate('''canvas => {
                    const capture = canvas.setPointerCapture;
                    canvas.setPointerCapture = () => {
                        canvas.setPointerCapture = capture;
                        throw new DOMException('Pointer was retired', 'NotFoundError');
                    };
                }''')
                page.mouse.down(); page.mouse.up()
                assert page.evaluate("notificationHistory.filter(x=>x.message.startsWith('シーン遷移：')).length")==transition_count
                page.mouse.down(); page.mouse.up()
                page.wait_for_function("count=>notificationHistory.filter(x=>x.message.startsWith('シーン遷移：')).length===count+1",arg=transition_count)
                page.locator('[data-action=doc-save]').click()
                expect(page.locator('[data-action=doc-save]')).to_be_disabled()
                saved = json.loads((tmp_path/'out/scene/sample.json').read_text())['assets']['ui']['button']['start']
                assert saved['repeat_width']==101 and saved['press_scale']==.8 and saved['sx']==2
                assert saved['state']['idle']['file']=='./assets/edge.png'
                assert saved['state']['idle']['repeat']['file']=='./assets/tile.png'
                assert saved['state']['on push']==saved['state']['idle']
                assert not errors, errors
            finally:
                browser.close()
    finally:
        native._close()


@pytest.mark.unit
@pytest.mark.parametrize('layout', [{'mode':'both','left':2,'right':3}, {'mode':'both','left':3,'right':3}, {'mode':'right'}, {'mode':'left'}])
def test_cap_layout_pixel_oracle(tmp_path, layout):
    (tmp_path/'assets').mkdir()
    edge,tile=make_materials(tmp_path)
    # Asymmetric per-pixel values, including transparency and discarded center.
    for x in range(edge.width):
        for y in range(edge.height):
            edge.putpixel((x,y),(x*35,y*20,x+y,90+x*20))
    result=compose_repeat(edge,tile,23,layout)
    left,right=(layout['left'],layout['right']) if layout['mode']=='both' else (edge.width,edge.width)
    for y in range(edge.height):
        for x in range(result.width):
            if x<left:
                expected=edge.getpixel((edge.width-1-x if layout['mode']=='right' else x,y))
            elif x>=result.width-right:
                offset=x-(result.width-right)
                expected=edge.getpixel((right-1-offset if layout['mode']=='left' else edge.width-right+offset,y))
            else:
                expected=tile.getpixel(((x-left)%tile.width,y))
            assert result.getpixel((x,y))==expected


@pytest.mark.integration
@pytest.mark.parametrize('invalid', [None, [], {'mode':'unknown'}, {'mode':'both','left':True,'right':2}, {'mode':'both','left':0,'right':2}, {'mode':'both','left':2.5,'right':2}, {'mode':'both','left':4,'right':3}, {'mode':'right','left':2}, {'mode':'both','left':2}, {'mode':'both','left':2,'right':2,'extra':1}])
def test_cap_layout_rejects_invalid(tmp_path, invalid):
    doc,button=repeat_button(tmp_path)
    button['state']['idle']['edge_layout']=invalid
    errors=[x for x in bridge.validate_scene(doc) if x['severity']=='error']
    assert errors or document_uv_errors(tmp_path,doc)
    with pytest.raises(ValueError): scene_image(tmp_path,'button',button)


@pytest.mark.integration
def test_cap_layout_after_uv_and_roundtrip(tmp_path):
    doc,button=repeat_button(tmp_path)
    edge,tile=make_materials(tmp_path)
    sheet=Image.new('RGBA',(10,24));sheet.paste(edge,(2,6));sheet.save(tmp_path/'assets/sheet.png')
    button['state']['idle'].update(file='./assets/sheet.png',uv={'u0':.2,'v0':.25,'u1':.8,'v1':.75},edge_layout={'mode':'both','left':2,'right':3})
    button['state']['on push']['edge_layout']={'mode':'right'}
    assert not document_uv_errors(tmp_path,doc)
    assert unpack_image(scene_image(tmp_path,'button',button)).tobytes()==compose_repeat(edge,tile,23,button['state']['idle']['edge_layout']).tobytes()
    native=NativeBridge(tmp_path)
    path='out/scene/sample.json'
    try:
        opened=native.request('/api/document/open',{'tool':'scene','path':path})
        saved=native.request('/api/document/save',{'tool':'scene','path':path,'data':doc,'expected_sha256':opened['data']['sha256'],'overwrite':True})
        assert saved['ok'],saved
        reread=native.request('/api/document/open',{'tool':'scene','path':path})
        assert reread['data']['data']==doc
        assert reread['data']['findings']==[]
        original=(tmp_path/path).read_bytes()
        button['repeat_width']=5
        invalid=native.request('/api/document/save',{'tool':'scene','path':path,'data':doc,'expected_sha256':reread['data']['sha256'],'overwrite':True})
        assert not invalid['ok']
        assert (tmp_path/path).read_bytes()==original
        del button['repeat_width']
        for state in button['state'].values(): del state['repeat']
        assert any('edge_layout' in f['message'] for f in bridge.validate_scene(doc))
    finally: native._close()


@pytest.mark.integration
def test_embedded_image_save_validation_checks_source_without_uv():
    child = {'file': './assets/../outside.png'}
    owner = {'default': 'off', 'state': {'on': {'file': './assets/button.png'},
                                        'off': {'file': './assets/button.png'}},
             'events': [{'type': 'show', 'asset': {'group': 'image', 'name': 'child', 'layer': 0,
                         'critical': False, 'prefetch': False, 'data': child}}]}
    doc = {'version': 2, 'scene': 'sample', 'assets': {
        'animation': {}, 'bgm': {}, 'se': {}, 'background': {},
        'ui': {'image': {}, 'button': {}, 'toggle button': {'owner': owner}, 'window': {}},
    }, 'asset_order': ['ui.toggle button.owner'], 'critical': [], 'prefetch': []}
    findings = bridge.validate_scene(doc)
    assert any('ui.toggle button.owner.events[0].asset.data' in item['message']
               and 'InvalidSegment' in item['message'] for item in findings)
    child['file'] = './assets/inside.png'
    assert bridge.validate_scene(doc) == []


@pytest.mark.integration
def test_embedded_window_save_validation_checks_cropped_source(tmp_path, monkeypatch):
    from server import scene_render

    assets = tmp_path / 'assets'
    assets.mkdir()
    with Image.new('RGBA', (12, 12)) as source:
        source.save(assets / 'window.png')
    window = {
        'file': './assets/window.png', 'size': {'width': 20, 'height': 20},
        'slice': {'left': 2, 'right': 2, 'top': 2, 'bottom': 2},
        'uv': {'u0': 0, 'v0': 0, 'u1': 1, 'v1': 1},
    }
    owner = {'events': [{'type': 'show', 'asset': {'group': 'window', 'data': window}}]}
    doc = {'assets': {'ui': {'toggle button': {'owner': owner}}}}
    assert document_uv_errors(tmp_path, doc) == []
    window['uv']['u1'] = 0.25
    errors = document_uv_errors(tmp_path, doc)
    assert len(errors) == 1
    assert 'ui.toggle button.owner.events[0].asset.data' in errors[0]
    del window['uv']
    monkeypatch.setattr(scene_render, 'MAX_SOURCE_PIXELS', 100)
    assert any('画素数が上限' in error for error in document_uv_errors(tmp_path, doc))
    with pytest.raises(ValueError, match='画素数が上限'):
        scene_image(tmp_path, 'window', window)


@pytest.mark.integration
def test_cap_layout_plist_restored_width(tmp_path):
    doc,button=repeat_button(tmp_path)
    source_dir=Path(__file__).parent/'fixtures'/'motion'
    for name in ('synthetic.plist','synthetic.png'):
        shutil.copyfile(source_dir/name,tmp_path/'assets'/name)
    part={'source':{'type':'plist_sprite','plist':'./assets/synthetic.plist','sprite':'synthetic_body.png','texture':'external'}}
    sprite=unpack_image(scene_image(tmp_path,'image',part))
    assert sprite.width>=2
    left=sprite.width//2;right=sprite.width-left
    layout={'mode':'both','left':left,'right':right}
    button['repeat_width']=sprite.width+3
    button['state']={key:{**part,'repeat':copy.deepcopy(part),'edge_layout':copy.deepcopy(layout)} for key in ('idle','on push')}
    assert document_uv_errors(tmp_path,doc)==[]
    actual=unpack_image(scene_image(tmp_path,'button',button))
    assert actual.crop((0,0,left,sprite.height)).tobytes()==sprite.crop((0,0,left,sprite.height)).tobytes()
    assert actual.crop((actual.width-right,0,actual.width,sprite.height)).tobytes()==sprite.crop((left,0,sprite.width,sprite.height)).tobytes()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_cap_layout_edit_save_and_reload(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    doc,button=repeat_button(tmp_path)
    button['state']['idle']['edge_layout']={'mode':'both','left':3,'right':3}
    (tmp_path/'out/scene/sample.json').write_text(json.dumps(doc),encoding='utf-8')
    native=NativeBridge(tmp_path)
    try:
        with pw.sync_playwright() as driver:
            browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1600,'height':1000})
                errors=[];page.on('pageerror',lambda err:errors.append(str(err)))
                page.expose_binding('native_request',lambda source,path,data=None:native.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=scene]').click()
                page.locator('[data-file="out/scene/sample.json"]').click()
                page.locator('[data-pick="button/start"]').click()
                page.locator('[data-action=scene-source]').click()
                expect(page.locator('#source-pixel-w')).to_have_value('6')
                page.locator('#source-edge-0-mode').select_option('both')
                page.locator('#source-edge-0-half').click()
                expect(page.locator('#source-edge-0-left')).to_have_value('3')
                expect(page.locator('#source-edge-0-right')).to_have_value('3')
                page.locator('#source-edge-0-left').fill('2')
                page.locator('#source-edge-0-right').fill('5')
                page.locator('#source-button-preview').click()
                expect(page.locator('#source-button-error')).to_contain_text('幅6px以下')
                page.locator('#source-edge-0-right').fill('3')
                page.locator('#source-button-copy').click()
                expect(page.locator('#source-edge-1-mode')).to_have_value('both')
                expect(page.locator('#source-edge-1-left')).to_have_value('2')
                page.locator('[data-source-state="on push"]').click()
                page.locator('#source-edge-1-mode').select_option('right')
                page.locator('#source-button-preview').click()
                expect(page.locator('#source-button-preview-size')).to_contain_text('23 × 12px')
                page.locator('#modal-host [data-action=submit]').click()
                expect(page.locator('.uv-dialog')).to_have_count(0)
                page.locator('[data-action=doc-save]').click()
                expect(page.locator('[data-action=doc-save]')).to_be_disabled()
                saved=json.loads((tmp_path/'out/scene/sample.json').read_text())['assets']['ui']['button']['start']
                assert saved['state']['idle']['edge_layout']=={'mode':'both','left':2,'right':3}
                assert saved['state']['on push']['edge_layout']=={'mode':'right'}
                page.locator('[data-action=scene-source]').click()
                expect(page.locator('#source-edge-0-left')).to_have_value('2')
                expect(page.locator('#source-edge-1-mode')).to_have_value('right')
                expect(page.locator('#source-pixel-w')).to_have_value('6')
                page.locator('#source-button-layout').select_option('single')
                page.locator('#modal-host [data-action=submit]').click()
                expect(page.locator('.uv-dialog')).to_have_count(0)
                assert page.evaluate("Object.values(state.doc.data.assets.ui.button.start.state).every(s=>!Object.hasOwn(s,'edge_layout')&&!Object.hasOwn(s,'repeat'))")
                assert not errors,errors
            finally:browser.close()
    finally:native._close()


# An atlas can contain unrelated regions: the caps need not be adjacent.
LEFT_UV = {'u0': 2/32, 'v0': 3/32, 'u1': 7/32, 'v1': 11/32}
RIGHT_UV = {'u0': 11/32, 'v0': 20/32, 'u1': 18/32, 'v1': 28/32}


def separate_cap_fixture(root):
    doc, button = repeat_button(root)
    folder = root / 'assets' / 'ui' / 'buttons'
    folder.mkdir(parents=True)
    sheet = Image.new('RGBA', (32, 32), (255, 0, 255, 255))
    # Distinct colors in every column and row detect accidental mirroring,
    # wrong UV origins, stretching or loss of alpha.
    for y in range(8):
        for x in range(5):
            sheet.putpixel((2+x, 3+y), (40+x, 20+y, 60, 180+x))
        for x in range(7):
            sheet.putpixel((11+x, 20+y), (170+x, 80+y, 30, 130+x))
    sheet.save(folder/'caps.png')
    tile = Image.new('RGBA', (3, 8), TILE_A)
    tile.putpixel((2, 0), TILE_B)
    tile.save(folder/'tile.png')
    part = {'file':'./assets/ui/buttons/caps.png','uv':copy.deepcopy(LEFT_UV),
            'repeat':{'file':'./assets/ui/buttons/tile.png'},
            'edge_layout':{'mode':'separate','right':{'file':'./assets/ui/buttons/caps.png','uv':copy.deepcopy(RIGHT_UV)}}}
    button.update(repeat_width=23,press_scale=.8,transition={'mode':'normal','scene':'game'})
    button['state']={key:copy.deepcopy(part) for key in ('idle','on push')}
    return doc, button, sheet, tile


@pytest.mark.integration
@pytest.mark.parametrize('width', [13, 23, 8192])
def test_separate_cap_independent_uv_and_rgba(tmp_path, width):
    doc,button,sheet,tile=separate_cap_fixture(tmp_path)
    button['repeat_width']=width
    assert document_uv_errors(tmp_path,doc)==[]
    assert not [f for f in bridge.validate_scene(doc) if f['severity']=='error']
    left=sheet.crop((2,3,7,11)); right=sheet.crop((11,20,18,28))
    result=unpack_image(scene_image(tmp_path,'button',button))
    assert result.size==(width,8)
    for y in range(8):
        for x in range(width):
            expected=left.getpixel((x,y)) if x<5 else right.getpixel((x-(width-7),y)) if x>=width-7 else tile.getpixel(((x-5)%3,y))
            assert result.getpixel((x,y))==expected
    assert unpack_image(scene_image(tmp_path,'button',button,'active')).tobytes()==result.tobytes()


@pytest.mark.integration
@pytest.mark.parametrize('invalid', ['missing','path','uv','height','width','malformed','generated','nested'])
def test_separate_cap_save_rejects_invalid_right_ref(tmp_path,invalid):
    doc,button,_,_=separate_cap_fixture(tmp_path)
    layout=button['state']['idle']['edge_layout']
    if invalid=='missing': layout['right']['file']='./assets/missing.png'
    elif invalid=='path': layout['right']['file']='./assets/../outside.png'
    elif invalid=='uv': layout['right']['uv']['u1']=1.2
    elif invalid=='height': layout['right']['uv']['v1']=27/32
    elif invalid=='width': button['repeat_width']=12
    elif invalid=='malformed': layout['right']=7
    elif invalid=='generated': layout['right']['file']='./assets/scene_generated/old.png'
    else:
        child=copy.deepcopy(button); child['state']['idle']['edge_layout']['right']['file']='./assets/missing.png'
        doc['assets']['ui']['toggle button']['switch']['events']=[{'type':'show','asset':{'group':'button','name':'nested','data':child}}]
    path='out/scene/sample.json'; original=(tmp_path/path).read_bytes()
    native=NativeBridge(tmp_path)
    try:
        opened=native.request('/api/document/open',{'tool':'scene','path':path})
        checked=native.request('/api/document/validate',{'tool':'scene','data':doc})
        assert checked['ok'] and not checked['data']['valid'],checked
        saved=native.request('/api/document/save',{'tool':'scene','path':path,'data':doc,'expected_sha256':opened['data']['sha256'],'overwrite':True})
        assert not saved['ok']
        assert (tmp_path/path).read_bytes()==original
    finally:native._close()


@pytest.mark.integration
def test_separate_cap_plist_source_and_roundtrip(tmp_path):
    doc,button=repeat_button(tmp_path)
    source_dir=Path(__file__).parent/'fixtures'/'motion'
    for name in ('synthetic.plist','synthetic.png'):
        shutil.copyfile(source_dir/name,tmp_path/'assets'/name)
    part={'source':{'type':'plist_sprite','plist':'./assets/synthetic.plist','sprite':'synthetic_body.png','texture':'external'}}
    sprite=unpack_image(scene_image(tmp_path,'image',part))
    button['repeat_width']=sprite.width*2+3
    button['state']={k:{**copy.deepcopy(part),'repeat':copy.deepcopy(part),'edge_layout':{'mode':'separate','right':copy.deepcopy(part)}} for k in ('idle','on push')}
    assert not document_uv_errors(tmp_path,doc)
    image=unpack_image(scene_image(tmp_path,'button',button))
    assert image.crop((image.width-sprite.width,0,image.width,sprite.height)).tobytes()==sprite.tobytes()
    native=NativeBridge(tmp_path); path='out/scene/sample.json'
    try:
        opened=native.request('/api/document/open',{'tool':'scene','path':path})
        saved=native.request('/api/document/save',{'tool':'scene','path':path,'data':doc,'expected_sha256':opened['data']['sha256'],'overwrite':True})
        assert saved['ok'],saved
        reopened=native.request('/api/document/open',{'tool':'scene','path':path})
        assert reopened['data']['data']==doc and reopened['data']['findings']==[]
    finally:native._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(),reason='Chromiumがありません')
def test_browser_separate_cap_uv_copy_and_folder_selection(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    doc,button,_,_=separate_cap_fixture(tmp_path)
    for part in button['state'].values():
        part.pop('edge_layout')
    path=tmp_path/'out/scene/sample.json';path.write_text(json.dumps(doc),encoding='utf-8')
    native=NativeBridge(tmp_path)
    try:
        with pw.sync_playwright() as driver:
            browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1600,'height':1000})
                errors=[]; page.on('pageerror',lambda err:errors.append(str(err)))
                requests=[]
                def request(source,path,data=None):
                    requests.append(path);return native.request(path,data)
                page.expose_binding('native_request',request)
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=scene]').click()
                page.locator('[data-file="out/scene/sample.json"]').click()
                page.locator('[data-pick="button/start"]').click()
                requests.clear()
                page.locator('[data-action=scene-source]').click()
                expect(page.locator('#source-pixel-w')).to_have_value('5')
                panel=page.locator('[data-browser="source-image"]')
                expect(panel.locator('[data-dir-current]')).to_have_text('assets/ui/buttons')
                expect(page.locator('#source-image')).to_have_value('assets/ui/buttons/caps.png')
                expect(page.locator('#source-image option')).to_have_count(2)
                assert not any(p.startswith('/api/files?kind=image') or p.startswith('/api/files?kind=atlas') for p in requests)
                expect(page.locator('#source-edge-0-mode option[value=both]')).to_have_count(0)
                expect(page.locator('#source-edge-1-panel')).to_be_hidden()
                page.locator('#source-edge-0-mode').select_option('separate')
                expect(page.locator('#source-edge-0-left-field')).to_be_hidden()
                expect(page.locator('#source-edge-0-right-field')).to_be_hidden()
                expect(page.locator('#source-button-parts button')).to_have_count(3)
                expect(page.locator('#source-variant option[value="idle:right"]')).to_have_count(1)
                expect(page.locator('#source-advanced-uv')).not_to_have_attribute('open','')
                expect(page.locator('#source-button-edit-heading')).to_contain_text('左端')
                page.locator('[data-source-part="idle:right"]').click()
                expect(page.locator('#source-button-edit-heading')).to_contain_text('右端')
                expect(page.locator('[data-source-part="idle:right"]')).to_have_attribute('aria-pressed','true')
                expect(page.locator('#source-image')).to_have_value('assets/ui/buttons/caps.png')
                page.locator('#source-copy-left').click()
                expect(page.locator('#source-pixel-w')).to_have_value('5')
                page.evaluate("""()=>{for(const [k,v] of Object.entries({x:11,y:20,w:7,h:8})){
                  const input=document.querySelector('#source-pixel-'+k);input.value=v;input.dispatchEvent(new Event('input',{bubbles:true}));}}""")
                page.locator('#source-pixel-apply').click()
                expect(page.locator('#source-v0')).to_have_value('0.625')
                # Navigation alone must preserve the selected image and independent UV.
                panel.locator('[data-dir-up]').click()
                expect(panel.locator('[data-dir-current]')).to_have_text('assets/ui')
                expect(page.locator('#source-image option')).to_have_count(0)
                expect(page.locator('#source-image-selected')).to_contain_text('assets/ui/buttons/caps.png')
                expect(page.locator('#source-pixel-y')).to_have_value('20')
                expect(page.locator('#source-button-copy')).to_be_hidden()
                expect(page.locator('#source-variant option[value="on push:right"]')).to_have_count(0)
                page.locator('#source-button-preview').click()
                expect(page.locator('#source-button-preview-size')).to_contain_text('23 × 8px')
                page.set_viewport_size({'width':800,'height':700})
                assert page.locator('.modal-content').evaluate('(el)=>el.scrollWidth<=el.clientWidth+1')
                expect(page.locator('#source-edge-0-left-field')).to_be_hidden()
                page.locator('#modal-host [data-action=submit]').click()
                expect(page.locator('.uv-dialog')).to_have_count(0)
                page.locator('[data-action=doc-save]').click()
                expect(page.locator('[data-action=doc-save]')).to_be_disabled()
                saved=json.loads(path.read_text())['assets']['ui']['button']['start']
                assert saved['state']['idle']['uv']==LEFT_UV
                assert saved['state']['idle']['edge_layout']=={'mode':'separate','right':{'file':'./assets/ui/buttons/caps.png','uv':RIGHT_UV}}
                assert saved['state']['on push']==saved['state']['idle']
                assert saved['transition']==button['transition'] and saved['press_scale']==.8
                page.locator('[data-action=scene-source]').click()
                page.locator('[data-source-part="idle:right"]').click()
                expect(page.locator('#source-pixel-y')).to_have_value('20')
                expect(page.locator('#source-pixel-w')).to_have_value('7')
                assert not errors,errors
            finally:browser.close()
    finally:native._close()
