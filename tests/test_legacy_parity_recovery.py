"""Parity bridging: current editor parity and multi-selection workflows."""
from __future__ import annotations

from browser_support import chromium_path

import json
import shutil
from pathlib import Path

import pytest
from PIL import Image

from server.native_bridge import NativeBridge
from server.native_html import build_html
from support import fixture


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromiumを使用できません')
def test_multiple_scene_assets_move_copy_paste_and_undo(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    d=fixture(tmp_path)
    files={
        'left':(-270,0,(230,45,45,255)),
        'right':(270,0,(45,190,230,255)),
    }
    d['assets']['ui']={k:{} for k in ('image','button','toggle button','window')}
    d['asset_order']=[]
    for name,(x,y,color) in files.items():
        Image.new('RGBA',(100,100),color).save(tmp_path/'assets'/f'{name}.png')
        d['assets']['ui']['image'][name]={'file':f'./assets/{name}.png','px':x,'py':y,'sx':1,'sy':1,'rotate':0}
        d['asset_order'].append('ui.image.'+name)
    location='out/scene/scene.json'
    (tmp_path/location).write_text(json.dumps(d),encoding='utf-8')
    bridge=NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as driver:
            browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1500,'height':950})
                problems=[]
                page.on('pageerror',lambda error: problems.append(str(error)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=scene]').click()
                page.locator(f'[data-file="{location}"]').click()
                page.locator('[data-pick="image/left"]').click()
                page.locator('[data-pick="image/right"]').click(modifiers=['Control'])
                assert set(page.evaluate('SceneStudio.selection()'))=={'image/left','image/right'}
                # Ctrl+C Ctrl+V: both assets are duplicated with one action.
                page.locator('#scene-edit').focus()
                page.keyboard.press('Control+c')
                page.keyboard.press('Control+v')
                page.wait_for_function('Object.keys(state.doc.data.assets.ui.image).length === 4')
                assert len(page.evaluate('SceneStudio.selection()'))==2
                page.keyboard.press('Control+z')
                page.wait_for_function('Object.keys(state.doc.data.assets.ui.image).length === 2')
                # Select both and move with one keypress, then undo atomically.
                page.locator('[data-pick="image/left"]').click()
                page.locator('[data-pick="image/right"]').click(modifiers=['Control'])
                page.locator('#scene-edit').focus()
                page.keyboard.press('ArrowRight')
                assert page.evaluate('state.doc.data.assets.ui.image.left.px')==-269
                assert page.evaluate('state.doc.data.assets.ui.image.right.px')==271
                page.keyboard.press('Control+z')
                assert page.evaluate('state.doc.data.assets.ui.image.left.px')==-270
                assert page.evaluate('state.doc.data.assets.ui.image.right.px')==270
                # Ctrl+A and Delete remove all the selected elements as one transaction.
                page.keyboard.press('Control+a')
                assert len(page.evaluate('SceneStudio.selection()'))==2
                page.keyboard.press('Delete')
                page.locator('#modal-host [data-action=submit]').click()
                page.wait_for_function('Object.keys(state.doc.data.assets.ui.image).length === 0')
                page.keyboard.press('Control+z')
                page.wait_for_function('Object.keys(state.doc.data.assets.ui.image).length === 2')
                page.locator('[data-pick="image/left"]').click()
                page.locator('#scene-iso-enable').check()
                page.locator('#scene-iso-x').fill('3')
                page.locator('#scene-iso-x').dispatch_event('change')
                assert page.evaluate('state.doc.data.assets.ui.image.left.isometric.x')==3
                assert page.evaluate('state.doc.data.assets.ui.image.left.px') != -270
                page.locator('#scene-edit').focus()
                page.keyboard.press('Control+z')
                assert page.evaluate('state.doc.data.assets.ui.image.left.isometric.x') != 3
                assert not problems,problems
            finally:
                browser.close()
    finally:
        bridge._close()


@pytest.mark.integration
@pytest.mark.compatibility
def test_scene_isometric_matches_old_projection_and_validation(tmp_path):
    from server.scene_isometric import to_world, from_world, validate_image_isometric
    from server.bridge import validate_scene
    samples=[(0,0,0,128,64), (1,3,0,128,64),(-2.5,7.75,2,132,55)]
    for x,y,z,w,h in samples:
        px,py=to_world(x,y,z,w,h)
        restored=from_world(px,py,z,w,h)
        assert restored==pytest.approx((x,y))
    iso={'x':2.0,'y':-3.0,'z':0.5,'tile_width':128.0,'tile_height':64.0,'snap':False}
    assert not validate_image_isometric({'isometric':iso}, 'image', True)
    assert validate_image_isometric({'isometric':iso}, 'button', False)
    assert validate_image_isometric({'isometric':{**iso,'tile_width':0}}, 'image', True)
    assert validate_image_isometric({'isometric':{**iso,'snap':'false'}}, 'image', True)
    obj={'version':2,'scene':'demo','assets':{'ui':{'image':{
        'iso':{'file':'./assets/a.png','px':0,'py':0,'sx':1,'sy':1,'rotate':0,'isometric':iso}},
        'button':{}},'animation':{}}}
    assert not [i for i in validate_scene(obj) if i['severity']=='error']
    obj['assets']['ui']['image']['iso']['isometric']['snap']='no'
    assert any('snap' in i['message'] for i in validate_scene(obj))


@pytest.mark.integration
@pytest.mark.compatibility
def test_viewer_png_export_restores_original_sprite_resolution(tmp_path):
    from server.viewer_export import export_sprite, export_motion
    source=Path(__file__).parent/'fixtures/motion'
    target=tmp_path/'assets/synthetic'
    target.mkdir(parents=True)
    for file in ('synthetic.plist','synthetic.ExportJson','synthetic.png'):
        shutil.copyfile(source/file,target/file)
    (tmp_path/'out').mkdir()
    sprite=export_sprite(tmp_path,target/'synthetic.plist','synthetic_head.png')
    assert sprite['width']==42 and sprite['height']==43
    saved=tmp_path/sprite['path']
    assert saved.exists()
    assert saved.read_bytes()[:8]==b'\x89PNG\r\n\x1a\n'
    duplicate=export_sprite(tmp_path,target/'synthetic.plist','synthetic_head.png')
    assert duplicate['path']!=sprite['path']
    assert saved.exists() and (tmp_path/duplicate['path']).exists()
    motion=export_motion(tmp_path,target/'synthetic.ExportJson','SyntheticActor','attack_in',0,{})
    assert motion['width']==620 and motion['height']==520
    assert (tmp_path/motion['path']).exists()
    from server.native_bridge import NativeBridge
    bridge=NativeBridge(tmp_path)
    try:
        raw=bridge.request('/api/atlas/open',{'path':'assets/synthetic/synthetic.plist'})
        assert raw['ok'],raw
        export=bridge.request('/api/viewer/export',{'kind':'sprite','path':'assets/synthetic/synthetic.plist',
                                                     'name':'synthetic_head.png'})
        assert export['ok'],export
        assert export['data']['width']==42
        assert export['data']['path'].startswith('out/viewer/')
        assert not (tmp_path/'out/assets').exists()
        assert not bridge.request('/api/viewer/export',{'kind':'sprite','path':'../secret.plist','name':'none'})['ok']
        assert not bridge.request('/api/viewer/export',{'kind':'sprite','path':'assets/synthetic/synthetic.plist',
                                                       'name':'synthetic_head.png','path_override':'/tmp'})['ok']
    finally:
        bridge._close()
