"""User-reported assets/image listing limit and lossless-animation regressions."""
from __future__ import annotations

from browser_support import chromium_path

import base64
import io
import shutil

import pytest
from PIL import Image

from server.native_bridge import NativeBridge
from server.native_html import build_html
from server.scene_animation_batch import _page_layout, _raster_sheet
from server.scene_render import scene_image
from support import fixture


@pytest.mark.integration
def test_actual_directories_are_listed_including_empty_and_after_file_limit(tmp_path):
    fixture(tmp_path)
    image_root=tmp_path/'assets/image'
    image_root.mkdir()
    for index in range(75):
        d=image_root/f'group_{index:02d}'
        d.mkdir()
        # A directory must not disappear just because it lacks an image.
        (d/'animation.plist').write_text('unrelated source')
    for index in range(1510):
        (image_root/'group_00'/f'file_{index:04d}.png').write_bytes(b'pixel')
    Image.new('RGBA',(2,3),(30,90,120,255)).save(image_root/'group_74'/'last.png')
    bridge=NativeBridge(tmp_path)
    try:
        folders=bridge.request('/api/scene/folder?kind=image&directory=assets%2Fimage')
        assert folders['ok'],folders
        assert len(folders['data']['directories'])==75
        assert folders['data']['directories'][-1]['path']=='assets/image/group_74'
        assert folders['data']['files']==[]
        mixed=bridge.request('/api/scene/folder?kind=scene_image&directory=assets%2Fimage%2Fgroup_74')
        assert mixed['ok'] and {f['name'] for f in mixed['data']['files']}=={'animation.plist','last.png'}
        atlas=bridge.request('/api/scene/folder?kind=atlas&directory=assets%2Fimage%2Fgroup_74')
        assert atlas['ok'] and [f['name'] for f in atlas['data']['files']]==['animation.plist']
        # Atlas replacement must not be limited to the first 1500 entries or seven levels.
        for index in range(1501):
            (image_root/'group_00'/f'atlas_{index:04d}.plist').write_text('source')
        deep=image_root.joinpath(*(['deep']*9));deep.mkdir(parents=True)
        (deep/'late.plist').write_text('source')
        generated=tmp_path/'assets/scene_generated';generated.mkdir()
        (generated/'ignored.plist').write_text('source')
        atlas_index=bridge.request('/api/files?kind=atlas')
        assert atlas_index['ok'] and len(atlas_index['data']['files'])==1577
        assert any(f['path'].endswith('/late.plist') for f in atlas_index['data']['files'])
        assert all('scene_generated' not in f['path'] for f in atlas_index['data']['files'])
        last=bridge.request('/api/scene/folder?kind=image&directory=assets%2Fimage%2Fgroup_74')
        assert last['ok'] and [f['name'] for f in last['data']['files']]==['last.png']
        very_large=bridge.request('/api/scene/folder?kind=image&directory=assets%2Fimage%2Fgroup_00')
        assert very_large['ok'] and len(very_large['data']['files'])==1510
        for invalid in ('assets%2F..%2Fout','%2Ftmp','assets%2Fimage%2Fmissing'):
            assert not bridge.request('/api/scene/folder?kind=image&directory='+invalid)['ok']
    finally:
        bridge._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(),reason='Chromium is unavailable')
def test_browser_shows_all_directories_inside_assets_image(tmp_path):
    from playwright.sync_api import sync_playwright, expect
    fixture(tmp_path)
    folder=tmp_path/'assets/image';folder.mkdir()
    for index in range(66):
        d=folder/f'folder_{index:02d}';d.mkdir()
    Image.new('RGBA',(7,9),(100,25,30,255)).save(folder/'folder_65'/'icon.png')
    bridge=NativeBridge(tmp_path)
    try:
        with sync_playwright() as pw:
            browser=pw.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1450,'height':1020})
                errors=[];page.on('pageerror',lambda error:errors.append(str(error)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route="scene"]').click()
                page.locator('[data-file="out/scene/sample.json"]').click()
                page.locator('[data-action="scene-add"]').click()
                page.locator('[data-open-dir="assets/image"]').click()
                expect(page.locator('[data-open-dir^="assets/image/folder_"]')).to_have_count(66)
                assert page.locator('[data-dir-count]').inner_text().startswith('66フォルダー')
                # The directory list is independently scrollable, not 3 rows tall.
                size=page.locator('.scene-folder-list').evaluate('el=>({client:el.clientHeight,scroll:el.scrollHeight})')
                assert size['scroll']>size['client']>=96,size
                page.locator('[data-open-dir="assets/image/folder_65"]').click()
                expect(page.locator('#new-file')).to_have_value('assets/image/folder_65/icon.png')
                persisted=bridge.request('/api/ui/preferences')['data']
                assert persisted['scene_asset_directory']=='assets/image/folder_65'
                assert not errors,errors
            finally:
                browser.close()
    finally:
        bridge._close()


@pytest.mark.integration
def test_animation_frame_sheet_uses_native_pixels_without_thumbnail(monkeypatch,tmp_path):
    from types import SimpleNamespace
    from server import scene_animation_batch
    width,height=513,385  # Both exceed the former 384px ceiling.
    raster=Image.new('RGBA',(width,height))
    for x in range(width):
        for y in range(height):
            raster.putpixel((x,y),((x*71+y)%256,(y*37+x)%256,(x+y*5)%256,(x*y)%256))
    calls={'prepare':0,'render':0}
    def fake_prepare(root,record):
        calls['prepare']+=1
        assert record['key']=='run'
        return {'raster_width':width,'raster_height':height,
                'width':width,'height':height,'bounds':[0,0,width,height],
                'movement':SimpleNamespace(duration=3),'is_ui':False,
                'model':SimpleNamespace(bones=[])}
    frames=[]
    def fake_render(prepared,frame):
        calls['render']+=1
        frames.append(frame)
        return raster.copy()
    monkeypatch.setattr(scene_animation_batch,'prepare_animation_raster',fake_prepare)
    monkeypatch.setattr(scene_animation_batch,'render_animation_raster',fake_render)
    sheet=_raster_sheet(tmp_path,{'key':'run'},0,8)
    assert calls=={'prepare':1,'render':8}
    assert frames==[0,1,2,2,2,2,2,2]
    assert sheet['tile_width']==width and sheet['tile_height']==height
    parts=sheet.get('pages',[sheet])
    for part in parts:
        with Image.open(io.BytesIO(base64.b64decode(part['image'].split(',',1)[1]))) as decoded:
            image=decoded.convert('RGBA')
        for index in range(part['count']):
            left=(index%part['columns'])*width
            top=(index//part['columns'])*height
            assert image.crop((left,top,left+width,top+height)).tobytes()==raster.tobytes()
    assert _page_layout(6000,2000,12)==(1,1)
    with pytest.raises(ValueError):
        _page_layout(6000,4000,12)
