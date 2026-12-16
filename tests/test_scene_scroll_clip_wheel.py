"""Pixel-level parity for the legacy Scene UI scroll viewport (wheel and clipping).

The older tests checked only scroll_offsets and did not detect children rendered
outside their clipping rectangle or a show-event child with a mismatched ref.
"""

from browser_support import chromium_path
import json
from copy import deepcopy
import shutil

import pytest
from PIL import Image, ImageDraw

from server.bridge import validate_scene
from server.scene_features import iter_scene_widgets
from server.native_bridge import NativeBridge
from server.native_html import build_html
from server.scene_buttons import iter_buttons

CHROMIUM = chromium_path()


def scene_doc(asset, *, event_child=False, horizontal=False):
    state={'file':'./assets/scroll.png',
           'uv':{'u0':0,'v0':0,'u1':1,'v1':1}}
    if event_child:
        controller={'default':'on','px':-350,'py':0,'sx':1,'sy':1,'rotate':0,
                    'state':{'off':state,'on':state},
                    'events':[{'type':'show','asset':{'group':'image','name':'child',
                                                    'layer':1,'data':asset}}]}
        ui={'image':{},'button':{},'toggle button':{'controller':controller},'window':{}}
        order=['ui.toggle button.controller']
        members=['ui.image.child']
    else:
        ui={'image':{'scroll_asset':asset},'button':{},'toggle button':{},'window':{}}
        order=['ui.image.scroll_asset']
        members=['ui.image.scroll_asset']
    return {'version':2,'scene':'sample',
            'assets':{'background':{},'se':{},'bgm':{},'ui':ui,'animation':{}},
            'asset_order':order,'scroll_groups':{
                'viewport':{'px':0,'py':0,'width':80 if horizontal else 100,
                            'height':100 if horizontal else 80,
                            'scroll_x':horizontal,'scroll_y':not horizontal,
                            'members':members}},'critical':[],'prefetch':[]}


def prepare(tmp_path, *, event_child=False, horizontal=False):
    assets=tmp_path/'assets';assets.mkdir(exist_ok=True)
    size=(220,80) if horizontal else (80,220)
    image=Image.new('RGBA',size,(240,35,20,255))
    painter=ImageDraw.Draw(image)
    if horizontal:painter.rectangle((110,0,220,80),fill=(10,180,50,255))
    else:painter.rectangle((0,110,80,220),fill=(10,180,50,255))
    image.save(assets/'scroll.png')
    asset={'file':'./assets/scroll.png','px':-40 if horizontal else 0,
           'py':0 if horizontal else -40,'sx':1,'sy':1,'rotate':0}
    doc=scene_doc(asset,event_child=event_child,horizontal=horizontal)
    location=tmp_path/'out/scene';location.mkdir(parents=True)
    (location/'sample.json').write_text(json.dumps(doc),encoding='utf-8')
    return doc


@pytest.mark.integration
@pytest.mark.compatibility
def test_event_scroll_members_are_valid_for_open_validate_and_save(tmp_path):
    doc = prepare(tmp_path, event_child=True)
    controller = doc['assets']['ui']['toggle button']['controller']
    controller['default'] = 'off'  # Existence does not depend on visibility.
    child = controller['events'][0]['asset']
    nested = {'group': 'toggle button', 'name': 'nested', 'layer': 2,
              'data': {'state': deepcopy(controller['state']), 'default': 'on',
                       'events': [{'type': 'show', 'asset': deepcopy(child)}]}}
    nested['data']['events'][0]['asset']['name'] = 'nested_image'
    nested['data']['events'][0]['asset']['layer'] = 3
    controller['events'].append({'type': 'show', 'asset': nested})
    for group, name, layer in [('button', 'event_button', 4), ('window', 'event_window', 5), ('animation', 'event_animation', 6)]:
        data = deepcopy(child['data'])
        if group == 'button':
            data.pop('file')
            data['state'] = {'idle': deepcopy(controller['state']['off']), 'on push': deepcopy(controller['state']['on'])}
        elif group == 'window':
            data.update(size={'width': 80, 'height': 100}, slice={'left': 1, 'right': 1, 'top': 1, 'bottom': 1})
        else:
            data.update(file='./assets/example.ExportJson', key='idle')
        controller['events'].append({'type': 'show', 'asset': {'group': group, 'name': name, 'layer': layer, 'data': data}})
    viewport = doc['scroll_groups']['viewport']
    prefix = 'ui.toggle button.controller.events'
    first_toggle = f'{prefix}[1].asset.data'
    assert [(reference, depth) for reference, _, _, depth in iter_scene_widgets(doc) if depth] == [
        (f'{prefix}[4].asset.data', 1),
        (f'{prefix}[3].asset.data', 1),
        (f'{prefix}[2].asset.data', 1),
        (first_toggle, 1),
        (f'{first_toggle}.events[0].asset.data', 2),
        (f'{prefix}[0].asset.data', 1),
    ]
    assert [reference for reference, _ in iter_buttons(doc)] == [f'{prefix}[2].asset.data']
    viewport['members'] += ['ui.toggle button.nested', 'ui.image.nested_image', 'ui.button.event_button', 'ui.window.event_window', 'animation.event_animation']
    path = tmp_path / 'out/scene/sample.json'
    original = json.dumps(doc).encode('utf-8')
    path.write_bytes(original)
    bridge = NativeBridge(tmp_path)
    try:
        opened = bridge.request('/api/document/open', {'tool': 'scene', 'path': 'out/scene/sample.json'})
        assert opened['ok'], opened
        assert opened['data']['findings'] == []
        assert opened['data']['data'] == doc
        assert path.read_bytes() == original
        checked = bridge.request('/api/document/validate', {'tool': 'scene', 'data': doc})
        assert checked['ok'] and checked['data']['valid'], checked
        saved = bridge.request('/api/document/save', {'tool': 'scene', 'path': 'out/scene/sample.json', 'data': doc, 'overwrite': True, 'expected_sha256': opened['data']['sha256']})
        assert saved['ok'], saved
        assert json.loads(path.read_text(encoding='utf-8')) == doc
        boundary = deepcopy(doc)
        boundary_viewport = boundary['scroll_groups']['viewport']
        boundary_viewport.update(px=1_000_000, py=-1_000_000)
        assert validate_scene(boundary) == []
        boundary_viewport['px'] += 1
        assert any('pxは±1000000' in issue['message'] for issue in validate_scene(boundary))
        invalid = deepcopy(doc)
        invalid['scroll_groups']['viewport']['members'].append('ui.image.missing')
        assert any('対象アセットがありません: ui.image.missing' in issue['message'] for issue in validate_scene(invalid))
        invalid = deepcopy(doc)
        members = invalid['scroll_groups']['viewport']['members']
        members.append(members[0])
        diagnostics = [issue['message'] for issue in validate_scene(invalid)]
        assert any('membersが重複' in message for message in diagnostics)
        assert not any('複数のグループ' in message for message in diagnostics)
        invalid = deepcopy(doc)
        invalid['scroll_groups']['duplicate'] = deepcopy(viewport)
        assert any('複数のグループ' in issue['message'] for issue in validate_scene(invalid))
        invalid = deepcopy(doc)
        invalid['assets']['ui']['image']['child'] = deepcopy(child['data'])
        assert any('参照名が重複' in issue['message'] for issue in validate_scene(invalid))
    finally:
        bridge._close()


def pixel(page,x,y):
    return page.evaluate('''([x,y]) => Array.from(document.querySelector('#scene-preview')
      .getContext('2d').getImageData(x,y,1,1).data)''',[x,y])[:3]


def open_scene(page,expected=(240,35,20)):
    page.locator('[data-route=scene]').click()
    page.locator('[data-file="out/scene/sample.json"]').click()
    page.wait_for_function('''(expected) => {
      const ctx=document.querySelector('#scene-preview')?.getContext('2d');
      return ctx&&Array.from(ctx.getImageData(640,360,1,1).data).slice(0,3).every((v,i)=>v===expected[i]);
    }''',arg=list(expected),timeout=15000)


def center(page):
    r=page.locator('#scene-preview').bounding_box()
    return (r['x']+r['width']/2,r['y']+r['height']/2)


@pytest.mark.browser
@pytest.mark.parametrize('event_child',[False,True])
@pytest.mark.skipif(not CHROMIUM,reason='Chromiumがありません')
def test_vertical_wheel_moves_only_clipped_assets(tmp_path,event_child):
    from playwright.sync_api import sync_playwright
    doc = prepare(tmp_path,event_child=event_child)
    bridge=NativeBridge(tmp_path)
    try:
        with sync_playwright() as pw:
            browser=pw.chromium.launch(headless=True,executable_path=CHROMIUM,args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1580,'height':1080})
                errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                open_scene(page)
                # Exact bounds: [910,1010] x [500,580], including edges.
                assert pixel(page,640,360)==[240,35,20]
                assert pixel(page,640,319)==[26,32,44]
                assert pixel(page,640,401)==[26,32,44]
                if event_child:
                    # The event child uses the canonical ui.image.child member ref.
                    page.locator('[data-action=scene-scroll]').click()
                    assert page.locator('[data-member="ui.image.child"]').count()==1
                    page.locator('#modal-host [data-action=cancel]').click()
                    # Saving must retain the canonical child membership, not just draw it.
                    page.locator('[data-pick="toggle button/controller"]').click()
                    page.locator('#scene-field-px').fill('-351')
                    page.locator('#scene-field-px').press('Control+s')
                    doc['assets']['ui']['toggle button']['controller']['px'] = -351
                    from playwright.sync_api import expect
                    expect(page.locator('#scene-save-status')).to_have_text('保存済み')
                    saved = json.loads((tmp_path/'out/scene/sample.json').read_text(encoding='utf-8'))
                    assert saved == doc
                x,y=center(page)
                page.mouse.move(x,y)
                page.mouse.down();page.mouse.move(x,y-45,steps=7);page.mouse.up()
                assert page.evaluate('SceneStudio.previewState().scroll.viewport') is None
                assert pixel(page,640,360)==[240,35,20]
                # Wheel must be issued over the actual viewport, not at the end
                # of the preceding drag (45 screen pixels above its centre).
                page.mouse.move(x,y)
                page.mouse.wheel(0,-120)
                page.wait_for_function('''() => SceneStudio.previewState().scroll.viewport?.y > 0''')
                page.wait_for_function('''() => document.querySelector('#scene-preview')
                  .getContext('2d').getImageData(640,360,1,1).data[1]===180''')
                assert pixel(page,640,360)==[10,180,50]
                assert pixel(page,640,319)==[26,32,44]
                assert pixel(page,640,401)==[26,32,44]
                page.mouse.wheel(0,120)
                page.wait_for_function('''() => SceneStudio.previewState().scroll.viewport?.y === 0''')
                page.wait_for_function('''() => document.querySelector('#scene-preview')
                  .getContext('2d').getImageData(640,360,1,1).data[0]===240''')
                assert not errors,errors
            finally:browser.close()
    finally:bridge._close()


@pytest.mark.browser
@pytest.mark.skipif(not CHROMIUM,reason='Chromiumがありません')
def test_horizontal_wheel_and_clip(tmp_path):
    from playwright.sync_api import sync_playwright
    prepare(tmp_path,horizontal=True)
    bridge=NativeBridge(tmp_path)
    try:
        with sync_playwright() as pw:
            browser=pw.chromium.launch(headless=True,executable_path=CHROMIUM,args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1580,'height':1080})
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                open_scene(page,expected=(10,180,50))
                assert pixel(page,599,360)==[26,32,44]
                assert pixel(page,681,360)==[26,32,44]
                x,y=center(page);page.mouse.move(x,y)
                page.mouse.wheel(0,-120)
                page.wait_for_function('''() => SceneStudio.previewState().scroll.viewport?.x > 0''')
                page.wait_for_function('''() => document.querySelector('#scene-preview')
                    .getContext('2d').getImageData(640,360,1,1).data[0]===240''')
                assert pixel(page,599,360)==[26,32,44]
                assert pixel(page,681,360)==[26,32,44]
            finally:browser.close()
    finally:bridge._close()


@pytest.mark.browser
@pytest.mark.parametrize('event_child',[False,True])
@pytest.mark.skipif(not CHROMIUM,reason='Chromiumがありません')
def test_editor_scroll_frame_drag_is_one_undoable_edit(tmp_path,event_child):
    from playwright.sync_api import sync_playwright, expect
    original=prepare(tmp_path,event_child=event_child)
    original['scroll_groups']['other']={'px':300,'py':150,'width':120,'height':90,
                                        'scroll_x':False,'scroll_y':True,'members':[]}
    path=tmp_path/'out/scene/sample.json'
    path.write_text(json.dumps(original),encoding='utf-8')
    bridge=NativeBridge(tmp_path)
    try:
        with sync_playwright() as pw:
            browser=pw.chromium.launch(headless=True,executable_path=CHROMIUM,args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1580,'height':1080})
                errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                open_scene(page)
                mode=page.locator('#scene-scroll-move')
                expect(mode).not_to_be_checked()
                mode.check()
                canvas=page.locator('#scene-edit')
                page.locator('#scene-zoom-in').click()
                r=canvas.bounding_box();scale=r['width']/1280*1.25
                x=r['x']+r['width']/2-50*scale+5
                y=r['y']+r['height']/2-40*scale-10
                page.mouse.move(x,y)
                expect(canvas).to_have_css('cursor','grab')
                page.mouse.down()
                page.mouse.move(x+80*scale,y-60*scale,steps=5)
                expect(canvas).to_have_css('cursor','grabbing')
                assert page.evaluate('state.doc.data')==original
                assert page.evaluate('state.history.length')==0
                # The temporary preview clips at the moved rectangle, without
                # writing the drag draft into the saveable document.
                page.wait_for_function('''() => document.querySelector('#scene-preview')
                    .getContext('2d').getImageData(640,360,1,1).data[0]===26''')
                page.mouse.up()
                page.wait_for_function('() => state.history.length === 1')
                result=page.evaluate('state.doc.data')
                group=result['scroll_groups']['viewport']
                assert abs(group['px']-80)<=2
                assert abs(group['py']-60)<=2
                expected=deepcopy(original)
                expected['scroll_groups']['viewport'].update(px=group['px'],py=group['py'])
                assert result==expected
                assert page.evaluate('state.history.length')==1
                expect(page.locator('#scene-save-status')).to_have_text('未保存')
                page.locator('[data-action=doc-undo]').click()
                expect(mode).to_be_checked()
                assert page.evaluate('state.doc.data')==original
                page.locator('[data-action=doc-redo]').click()
                assert page.evaluate('state.doc.data')==expected
                page.locator('[data-scroll-edit="viewport"]').click()
                expect(page.locator('#group-px')).to_have_value(str(group['px']))
                expect(page.locator('#group-py')).to_have_value(str(group['py']))
                page.locator('#modal-host [data-action=cancel]').click()
                page.locator('[data-action=doc-save]').click()
                expect(page.locator('#scene-save-status')).to_have_text('保存済み')
                assert json.loads(path.read_text(encoding='utf-8'))==expected
                assert not errors,errors
            finally:browser.close()
    finally:bridge._close()


@pytest.mark.browser
@pytest.mark.skipif(not CHROMIUM,reason='Chromiumがありません')
def test_editor_scroll_frame_drag_cancel_click_and_asset_drag(tmp_path):
    from playwright.sync_api import sync_playwright, expect
    original=prepare(tmp_path)
    bridge=NativeBridge(tmp_path)
    try:
        with sync_playwright() as pw:
            browser=pw.chromium.launch(headless=True,executable_path=CHROMIUM,args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1580,'height':1080})
                errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                open_scene(page)
                canvas=page.locator('#scene-edit');r=canvas.bounding_box();scale=r['width']/1280
                x=r['x']+r['width']/2-50*scale+5
                y=r['y']+r['height']/2-40*scale-10
                mode=page.locator('#scene-scroll-move')
                expect(mode).not_to_be_checked()
                page.locator('#scene-clear-selection').click()
                # The old handle position and exposed left border must not drag the frame while locked.
                for sx,sy in [(x,y),(r['x']+r['width']/2-50*scale,r['y']+r['height']/2)]:
                    page.mouse.move(sx,sy)
                    expect(canvas).to_have_css('cursor','crosshair')
                    page.mouse.down();page.mouse.move(sx+35,sy+20,steps=5);page.mouse.up()
                    assert page.evaluate('state.doc.data.scroll_groups')==original['scroll_groups']
                    # An overlapping asset may receive the drag instead. Restore it for the next check.
                    if page.evaluate('state.history.length'):
                        page.locator('[data-action=doc-undo]').click()
                    expect(mode).not_to_be_checked()
                    if page.locator('#scene-clear-selection').is_enabled():page.locator('#scene-clear-selection').click()
                assert page.evaluate('state.doc.data')==original
                assert page.evaluate('state.history.length')==0
                mode.check()
                page.mouse.click(x,y)
                assert page.evaluate('state.history.length')==0
                for cancel in ('escape','pointercancel'):
                    page.mouse.move(x,y);page.mouse.down();page.mouse.move(x+45,y+35,steps=5)
                    if cancel=='escape':page.keyboard.press('Escape')
                    else:canvas.evaluate('el => el.dispatchEvent(new PointerEvent("pointercancel", {pointerId:1,bubbles:true}))')
                    page.mouse.up()
                    assert page.evaluate('state.doc.data')==original
                    assert page.evaluate('state.history.length')==0
                    expect(page.locator('#scene-save-status')).to_have_text('保存済み')
                # Disabling during a captured drag discards the draft.
                page.mouse.move(x,y);page.mouse.down();page.mouse.move(x+45,y+35,steps=5)
                mode.evaluate('el => {el.checked=false;el.dispatchEvent(new Event("change",{bubbles:true}));}')
                page.mouse.up()
                assert page.evaluate('state.doc.data')==original
                assert page.evaluate('state.history.length')==0
                expect(mode).not_to_be_checked()
                page.locator('#scene-snap').uncheck()
                cx=r['x']+r['width']/2;cy=r['y']+r['height']/2+40*scale
                page.mouse.move(cx,cy);page.mouse.down();page.mouse.move(cx+35,cy+20,steps=5);page.mouse.up()
                result=page.evaluate('state.doc.data')
                assert result['scroll_groups']==original['scroll_groups']
                assert result['assets']['ui']['image']['scroll_asset']['px']>0
                assert page.evaluate('state.history.length')==1
                assert not errors,errors
            finally:browser.close()
    finally:bridge._close()
