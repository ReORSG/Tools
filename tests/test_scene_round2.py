"""Scene 2026-11-24 regression: Cocos animation scale, scroll, transforms, drafts and folder UX."""
from __future__ import annotations

from browser_support import chromium_path

import json
import math
import re
import shutil
from pathlib import Path

import pytest
from PIL import Image
from server.native_bridge import NativeBridge
from server.native_html import build_html
from server.scene_render import scene_image
from server.scene_render import scene_animation_bounds

from support import fixture


@pytest.mark.integration
def test_animation_scene_uses_original_motion_bounds_not_fixed_thumbnail(tmp_path):
    source=Path(__file__).parent/'fixtures/motion'
    dest=tmp_path/'assets/motions'
    dest.mkdir(parents=True)
    for filename in ('synthetic.ExportJson','synthetic.plist','synthetic.png'):
        shutil.copyfile(source/filename,dest/filename)
    record={'file':'./assets/motions/synthetic.ExportJson','key':'attack_in'}
    bounds=scene_animation_bounds(tmp_path,record)
    result=scene_image(tmp_path,'animation',record,frame=0)
    assert result['bounds']==list(bounds)
    assert math.isclose(result['width'],bounds[2]-bounds[0])
    assert math.isclose(result['height'],bounds[3]-bounds[1])
    assert result['width']<200 and result['height']<200
    assert not result['approximation']
    assert (result['bounds'][0]+result['bounds'][2])/2 != 0  # moving pose's asymmetric world origin
    assert result['preview_width']<200
    # Both original frame data and atlas sprites survive with opaque pixels.
    import base64,io
    with Image.open(io.BytesIO(base64.b64decode(result['image'].split(',',1)[1]))) as img:
        assert img.getchannel('A').getbbox() is not None


@pytest.mark.integration
def test_preferences_preserve_last_tool_and_asset_directory(tmp_path):
    bridge=NativeBridge(tmp_path)
    try:
        assert bridge.request('/api/ui/preferences',{'scene_asset_directory':'assets/characters/group_1'})['ok']
        assert bridge.request('/api/ui/preferences',{'last_tool':'scene'})['ok']
        read=bridge.request('/api/ui/preferences')['data']
        assert read['scene_asset_directory']=='assets/characters/group_1'
        assert read['last_tool']=='scene'
        assert not bridge.request('/api/ui/preferences',{'scene_asset_directory':'assets/../secret'})['ok']
    finally:
        bridge._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(),reason='Chromiumがありません')
def test_scene_browser_scroll_layer_controls_picker_and_draft(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    data=fixture(tmp_path)
    assets=tmp_path/'assets'
    (assets/'ui').mkdir()
    Image.new('RGBA',(80,80),(230,40,40,255)).save(assets/'red.png')
    Image.new('RGBA',(40,40),(40,230,40,255)).save(assets/'green.png')
    Image.new('RGBA',(35,35),(40,40,220,255)).save(assets/'ui'/'sub.png')
    data['assets']['background']={}
    data['assets']['ui']={k:{} for k in ('image','button','toggle button','window')}
    data['assets']['ui']['image']={
        'scroll_member':{'file':'./assets/red.png','px':0,'py':0,'sx':1,'sy':1,'rotate':0},
        'foreground':{'file':'./assets/green.png','px':0,'py':0,'sx':1,'sy':1,'rotate':0}}
    data['asset_order']=['ui.image.scroll_member','ui.image.foreground']
    data['scroll_groups']={'items':{'px':0,'py':0,'width':90,'height':40,
                                  'scroll_x':False,'scroll_y':True,'members':['ui.image.scroll_member']}}
    path=tmp_path/'out/scene/sample.json'
    path.write_text(json.dumps(data),encoding='utf-8')
    bridge=NativeBridge(tmp_path)
    # An unresolved draft is a separate file and must never be silently overwritten.
    other=json.loads(path.read_text())
    other['assets']['ui']['image']['scroll_member']['px']=41
    opened=bridge.request('/api/document/open',{'tool':'scene','path':'out/scene/sample.json'})['data']
    assert bridge.request('/api/draft/save',{'tool':'scene','path':'out/scene/sample.json',
        'data':other,'source_sha256':opened['sha256']})['ok']
    try:
        with playwright.sync_playwright() as driver:
            browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1520,'height':990})
                failures=[]
                page.on('pageerror',lambda error:failures.append(str(error)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=scene]').click()
                page.locator('[data-file="out/scene/sample.json"]').click()
                expect(page.locator('#scene-draft-review')).to_be_visible()
                assert page.evaluate("SceneStudio.previewOrder()") == data['asset_order']
                # Interleaved drawing follows the JSON, with the green foreground on top.
                expect(page.locator('#scene-preview')).to_be_visible()
                page.wait_for_function("() => {const p=document.getElementById('scene-preview');const d=p.getContext('2d').getImageData(640,360,1,1).data;return d[1]>150&&d[0]<100}")
                # Scroll wheel advances the viewport, not an arbitrary frontmost group.
                box=page.locator('#scene-preview').bounding_box()
                page.mouse.move(box['x']+box['width']/2,box['y']+box['height']/2)
                page.mouse.wheel(0,-120)
                page.wait_for_function("() => SceneStudio.previewState().scroll.items?.y>0")
                # Draft opens only when requested, with two explicit decisions.
                page.locator('#scene-draft-review').click()
                expect(page.locator('.scene-draft-dialog')).to_be_visible()
                expect(page.locator('.draft-diff-table').first).to_contain_text('scroll_member')
                expect(page.locator('[data-draft-restore]')).to_be_visible()
                expect(page.locator('[data-draft-discard]')).to_be_visible()
                page.locator('[data-draft-close]').click()
                expect(page.locator('#scene-draft-review')).to_be_visible()
                # The folder picker remembers the last visited directory.
                page.locator('[data-action=scene-add]').click()
                expect(page.locator('#new-file')).to_be_visible()
                page.locator('[data-open-dir="assets/ui"]').click()
                expect(page.locator('#new-file')).to_have_value('assets/ui/sub.png')
                page.locator('#modal-host [data-action=cancel]').click()
                assert bridge.request('/api/ui/preferences')['data']['scene_asset_directory']=='assets/ui'
                page.locator('[data-action=scene-add]').click()
                expect(page.locator('#new-file')).to_have_value('assets/ui/sub.png')
                page.locator('#modal-host [data-action=cancel]').click()
                # Resolve draft and verify current scene is NOT overwritten.
                page.locator('#scene-draft-review').click()
                page.locator('[data-draft-discard]').click()
                expect(page.locator('#scene-draft-review')).to_be_hidden()
                assert bridge.request('/api/draft?tool=scene&path=out/scene/sample.json')['data']['draft'] is None
                assert page.evaluate('state.doc.data.assets.ui.image.scroll_member.px')==0
                assert not failures,failures
            finally:
                browser.close()
    finally:
        bridge._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(),reason='Chromiumがありません')
def test_scene_drag_handles_modify_scale_rotation_and_undo(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    data=fixture(tmp_path)
    data['assets']['background']={}
    data['assets']['ui']['image']['left'].update(px=0,py=0,sx=2,sy=2,rotate=0)
    path=tmp_path/'out/scene/sample.json';path.write_text(json.dumps(data),encoding='utf-8')
    bridge=NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as driver:
            browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1520,'height':940})
                failures=[]
                page.on('pageerror',lambda error:failures.append(str(error)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=scene]').click()
                page.locator('[data-file="out/scene/sample.json"]').click()
                page.locator('[data-pick="image/left"]').click()
                canvas=page.locator('#scene-edit')
                expect(canvas).to_be_visible()
                page.wait_for_function("() => state.doc && SceneStudio.readEntries().length===4")
                # Source UV is 60x60, scale=2: top-right corner is x=700,y=300.
                rect=canvas.bounding_box()
                at=lambda x,y:(rect['x']+x*rect['width']/1280,rect['y']+y*rect['height']/720)
                x,y=at(700,300)
                page.mouse.move(x,y);page.mouse.down()
                xx,yy=at(740,275)
                page.mouse.move(xx,yy,steps=6);page.mouse.up()
                page.wait_for_function("() => state.doc.data.assets.ui.image.left.sx>2.3")
                updated=page.evaluate('state.doc.data.assets.ui.image.left')
                assert updated['sy']>2.3
                assert updated['px']==0 and updated['py']==0
                # Rotation handle extends above the selected top edge.
                sy=updated['sy'];rotation_handle_y=360-30*sy-55
                x,y=at(640,rotation_handle_y)
                page.mouse.move(x,y);page.mouse.down()
                xx,yy=at(680,rotation_handle_y+18)
                page.mouse.move(xx,yy,steps=6);page.mouse.up()
                page.wait_for_function("() => Math.abs(state.doc.data.assets.ui.image.left.rotate)>.05")
                result=page.evaluate('state.doc.data.assets.ui.image.left')
                assert result['sx']>2 and result['sy']>2
                page.locator('[data-action=doc-undo]').click()
                page.wait_for_function('() => Math.abs(state.doc.data.assets.ui.image.left.rotate)<.001')
                page.locator('[data-action=doc-redo]').click()
                page.wait_for_function('() => Math.abs(state.doc.data.assets.ui.image.left.rotate)>.05')
                assert not failures,failures
                page.locator('[data-action=doc-save]').click()
                expect(page.locator('[data-action=doc-save]')).to_be_disabled()
                saved=json.loads(path.read_text())['assets']['ui']['image']['left']
                assert saved['rotate']==result['rotate']
                assert saved['sx']==result['sx']
            finally:browser.close()
    finally:bridge._close()

@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(),reason='Chromiumがありません')
def test_scene_draft_restored_to_working_copy_then_explicitly_saved(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    doc=fixture(tmp_path)
    path='out/scene/sample.json'
    source=tmp_path/path
    updated=json.loads(source.read_text())
    updated['assets']['ui']['image']['left']['px']=371
    bridge=NativeBridge(tmp_path)
    read=bridge.request('/api/document/open',{'tool':'scene','path':path})['data']
    assert bridge.request('/api/draft/save',{'tool':'scene','path':path,'data':updated,'source_sha256':read['sha256']})['ok']
    try:
        with playwright.sync_playwright() as driver:
            browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1460,'height':940})
                errors=[]
                page.on('pageerror',lambda err:errors.append(str(err)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=scene]').click()
                page.locator(f'[data-file="{path}"]').click()
                expect(page.locator('#scene-draft-review')).to_be_visible()
                # Not applied automatically and no forced modal on scene selection.
                assert page.locator('.scene-draft-dialog').count()==0
                assert page.evaluate('state.doc.data.assets.ui.image.left.px')==-300
                page.locator('#scene-draft-review').click()
                page.locator('[data-draft-restore]').click()
                expect(page.locator('#scene-draft-review')).to_be_hidden()
                expect(page.locator('#scene-save-status')).to_have_text('未保存')
                assert page.evaluate('state.doc.data.assets.ui.image.left.px')==371
                assert json.loads(source.read_text())['assets']['ui']['image']['left']['px']==-300
                assert bridge.request(f'/api/draft?tool=scene&path={path}')['data']['draft'] is None
                page.locator('[data-action=doc-save]').click()
                expect(page.locator('#scene-save-status')).to_have_text('保存済み')
                assert json.loads(source.read_text())['assets']['ui']['image']['left']['px']==371
                assert not errors,errors
            finally:browser.close()
    finally:bridge._close()
