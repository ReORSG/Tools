"""Tests for the reported Scene, Formation, Quest and viewer regressions."""
from __future__ import annotations
import io
import json
from pathlib import Path
import pytest
from PIL import Image
from server.native_bridge import NativeBridge
from server.native_html import build_html
from server.formation_csv import normalize_formation_csv

from support import CHROME, create_scene, open_browser, canvas_xy

def sample_csv(slots: int) -> str:
    cells=['1','例','']
    for n in range(1,6):
        cells += [str(n),'NONE'] if n<=slots else ['','']
    return 'ID,Name,Description,GridID1,Effect,GridID2,Effect,GridID3,Effect,GridID4,Effect,GridID5,Effect\n'+','.join(cells)+'\n'

@pytest.mark.unit
def test_formation_one_to_five_slots():
    for n in range(1,6):
        assert normalize_formation_csv(sample_csv(n)).startswith(b'\xef\xbb\xbf')
    with pytest.raises(ValueError,match='5マス'):
        normalize_formation_csv(sample_csv(0))


@pytest.mark.integration
def test_fixed_offline_item_master_utf8_csv(tmp_path):
    native=NativeBridge(tmp_path)
    try:
        none=native.request('/api/quest/item-master')
        assert none['ok'] and not none['data']['found']
        path=tmp_path/'out/data/item/offline_item_master.csv'
        path.parent.mkdir(parents=True)
        path.write_text('ID,Name,IconFileName\n301,回復薬,heal.png\n302,護符,charm.png\n',encoding='utf-8-sig')
        result=native.request('/api/quest/item-master')
        assert result['ok'] and result['data']['items']=={'301':'回復薬','302':'護符'}
        path.write_text('ID,Name,IconFileName\n301,回復薬,heal.png\n',encoding='utf-8')
        assert native.request('/api/quest/item-master')['data']['items']=={'301':'回復薬'}
        path.write_text('ID,Name,IconFileName\n301,回復薬,x.png\n301,重複,y.png\n',encoding='utf-8')
        assert not native.request('/api/quest/item-master')['ok']
    finally:native._close()





@pytest.mark.browser
@pytest.mark.skipif(not CHROME,reason='Chromiumがありません')
def test_scene_preview_scroll_toggle_audio_and_layers(tmp_path):
    from playwright.sync_api import expect
    scene=create_scene(tmp_path)
    target=tmp_path/'out/scene/test.json';target.parent.mkdir(parents=True)
    target.write_text(json.dumps(scene,ensure_ascii=False),encoding='utf8')
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        # Observe audio playback calls without requiring the headless environment's audio device.
        page.evaluate('() => {window.__played=[];window.__players=[]; window.Audio=class {constructor(url){this.src=url;this.handlers={};window.__players.push(this)} addEventListener(t,cb){this.handlers[t]=cb} play(){window.__played.push(this.src);return Promise.resolve()} pause(){}}}')
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/test.json"]').click()
        expect(page.locator('#scene-preview')).to_be_visible(timeout=8000)
        # Toggle group never permits all OFF.
        x,y=canvas_xy(page,-250,0);page.mouse.click(x,y)
        x,y=canvas_xy(page,-100,0);page.mouse.click(x,y)
        x,y=canvas_xy(page,-100,0);page.mouse.click(x,y)
        assert page.evaluate("SceneStudio.previewState().toggles['toggle button/right']") is True
        assert page.evaluate("SceneStudio.previewState().toggles['toggle button/left']") is False
        # Pressing a sound button invokes the local audio bridge and attempts playback.
        x,y=canvas_xy(page,0,-200);page.mouse.click(x,y)
        page.wait_for_function('() => window.__played.length>0',timeout=7000)
        assert page.evaluate('window.__played[0].startsWith("data:audio/wav;base64,")')
        # Five simultaneous requests are allowed, the sixth is discarded.
        for _ in range(8):page.mouse.click(x,y)
        page.wait_for_function('() => window.__played.length===5')
        page.wait_for_timeout(150)
        assert page.evaluate('window.__played.length')==5
        page.evaluate('() => window.__players[0].handlers.ended()')
        page.mouse.click(x,y)
        page.wait_for_function('() => window.__played.length===6')
        # Scroll groups use the mouse wheel, rather than pointer dragging.
        x,y=canvas_xy(page,0,200)
        page.mouse.move(x,y);page.mouse.wheel(0,-120)
        page.wait_for_function('() => SceneStudio.previewState().scroll.list?.y > 0')
        before=page.evaluate('SceneStudio.previewState().scroll.list.y')
        page.mouse.down();page.mouse.move(x,y-40,steps=8);page.mouse.up()
        assert page.evaluate('SceneStudio.previewState().scroll.list.y') == before
        # Snap controls have returned to the scene toolbar.
        for key in ('#scene-snap-align','#scene-snap-gap','#scene-snap-size'):
            assert page.locator(key).is_visible()
        assert not errors,errors
        assert not requests,requests
    finally:
        browser.close();pw.stop();native._close()

@pytest.mark.browser
@pytest.mark.skipif(not CHROME,reason='Chromiumがありません')
def test_quest_inline_status_picker_and_item_name(tmp_path):
    from playwright.sync_api import expect
    target=tmp_path/'out/quest/101.json';target.parent.mkdir(parents=True)
    root=Path(__file__).resolve().parent
    target.write_bytes((root/'fixtures/quest/101.json').read_bytes())
    item=tmp_path/'out/data/item/offline_item_master.csv';item.parent.mkdir(parents=True)
    item.write_text('ID,Name,IconFileName\n301,試験用の薬,test.png\n',encoding='utf8')
    sprite_dir=tmp_path/'assets/image/character/sprite'
    sprite_dir.mkdir(parents=True)
    (sprite_dir/'mini_9001_l.ExportJson').write_text('{}',encoding='utf-8')
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=quest]').click()
        page.locator('[data-file="out/quest/101.json"]').click()
        page.locator('#quest-grid [data-quest-slot="1"]').click()
        expect(page.locator('[data-inline-status="hp"]')).to_be_visible()
        assert page.locator('[data-action=quest-edit-status]').count()==0
        hp=page.locator('[data-inline-status="hp"]');hp.fill('999');hp.press('Tab')
        assert page.evaluate("state.doc.data.enemy_status['9001'].hp") == 999
        page.locator('[data-action=quest-change-enemy]').click()
        expect(page.locator('#quest-pick-search')).to_be_visible()
        assert page.locator('#quest-pick-list [data-pick-enemy]').count()>=1
        assert page.locator('#modal-host [data-action=cancel]').count()==0
        page.locator('#modal-host [data-action=submit]').click()
        expect(page.locator('.quest-item-name')).to_contain_text('試験用の薬')
        assert not errors,errors
    finally:
        browser.close();pw.stop();native._close()

@pytest.mark.browser
@pytest.mark.skipif(not CHROME,reason='Chromiumがありません')
def test_scene_animation_advances_on_preview_canvas(tmp_path):
    """Frames must advance on the preview, not solely inside a separate modal."""
    import shutil as _shutil
    scene=create_scene(tmp_path)
    source=Path(__file__).resolve().parent/'fixtures/motion'
    for name in ('synthetic.ExportJson','synthetic.plist','synthetic.png'):
        _shutil.copy(source/name,tmp_path/'assets'/name)
    scene['assets']['animation']={'character':{
        'file':'./assets/synthetic.ExportJson','key':'attack','px':0,'py':0,'sx':1,'sy':1,'rotate':0}}
    scene['asset_order'].append('animation.character')
    target=tmp_path/'out/scene/test.json';target.parent.mkdir(parents=True)
    target.write_text(json.dumps(scene,ensure_ascii=False),encoding='utf8')
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    captured=[]
    original=native.request
    def monitored(path,data=None):
        if path=='/api/scene/animation-sheet' and isinstance(data,dict):
            captured.append((data.get('start'),data.get('count')))
        return original(path,data)
    # Frames are now pre-baked in asynchronous sprite sheets, not sent as
    # separate scene/image payloads for every tick.
    page.expose_binding('monitored_request',lambda source,path,data=None:monitored(path,data))
    page.evaluate('() => {window.pywebview.api.request=(p,d)=>window.monitored_request(p,d)}')
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/test.json"]').click()
        page.wait_for_function('() => SceneStudio.previewState().animationFrame > 3')
        # A blank status can occur before the first sheet request is scheduled.
        # Wait for an actual native invocation instead of a transient UI state.
        import time
        deadline=time.monotonic()+12
        def has_batch():
            return any(isinstance(start, int) and isinstance(count, int) and count > 1
                       for start, count in captured)
        while not has_batch() and time.monotonic() < deadline:
            page.wait_for_timeout(100)
        assert has_batch(), captured
        page.wait_for_function('() => document.querySelector("#scene-render-status")?.textContent === ""',timeout=12000)
        assert not errors,errors
        assert not requests,requests
    finally:browser.close();pw.stop();native._close()

@pytest.mark.browser
@pytest.mark.skipif(not CHROME,reason='Chromiumがありません')
def test_scene_scroll_content_respects_layer_order(tmp_path):
    """A normal asset above a scroll group must cover the group's pixels."""
    from playwright.sync_api import expect
    scene=create_scene(tmp_path)
    scene['assets']['ui']['image']['over']['px']=0
    scene['assets']['ui']['image']['over']['py']=200
    target=tmp_path/'out/scene/test.json';target.parent.mkdir(parents=True)
    target.write_text(json.dumps(scene,ensure_ascii=False),encoding='utf8')
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/test.json"]').click()
        expect(page.locator('#scene-preview')).to_be_visible(timeout=7000)
        # Image decoding and canvas painting are async: wait for actual pixels.
        def color_at():
            return page.evaluate('''() => [...document.getElementById('scene-preview').getContext('2d').getImageData(640,160,1,1).data]''')
        page.wait_for_function('''() => {const c=document.getElementById('scene-preview'); if(!c)return false;
            const p=c.getContext('2d').getImageData(640,160,1,1).data;
            return p[0]===80 && p[1]===160 && p[2]===230;}''',timeout=7500)
        assert color_at()[:3]==[80,160,230]
        assert not errors,errors
        assert not requests,requests
    finally:browser.close();pw.stop();native._close()


@pytest.mark.integration
def test_hca_preview_requires_explicit_consent_and_bounded_decoder(tmp_path):
    import hashlib
    from server.audio_preview import audio_preview
    from server.storage import StorageError
    import base64
    root=tmp_path
    asset=root/'assets/test.hca';asset.parent.mkdir(exist_ok=True)
    asset.write_bytes(b'fixture only: no original source data')
    decoder=root/'vgmstream-win64/vgmstream-cli.exe';decoder.parent.mkdir()
    script='''#!/usr/bin/env python3
import sys,wave
from pathlib import Path
args=sys.argv
output=Path(args[args.index('-o')+1]); output.parent.mkdir(parents=True,exist_ok=True)
with wave.open(str(output),'wb') as wav:
 wav.setnchannels(1);wav.setsampwidth(2);wav.setframerate(8000)
 # Exceed both the former audio cap and the generic document read cap.
 wav.writeframes(b'\\0'*(33*1024*1024))
'''
    decoder.write_text(script)
    decoder.chmod(0o700)
    with pytest.raises(StorageError,match='許可'):
        audio_preview(root,'assets/test.hca',asset)
    converted=audio_preview(root,'assets/test.hca',asset,allow_hca=True)
    header,payload=converted['uri'].split(',',1)
    assert header=='data:audio/wav;base64'
    decoded=base64.b64decode(payload)
    assert decoded.startswith(b'RIFF') and len(decoded)>32*1024*1024
    assert converted['sha256']==hashlib.sha256(asset.read_bytes()).hexdigest()

@pytest.mark.browser
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_scene_right_click_places_asset_at_clicked_coordinates(tmp_path):
    """Restore original Scene UX: canvas context menu inserts at the clicked world point."""
    from playwright.sync_api import expect
    scene=create_scene(tmp_path)
    target=tmp_path/'out/scene/test.json'
    target.parent.mkdir(parents=True)
    target.write_text(json.dumps(scene,ensure_ascii=False),encoding='utf8')
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/test.json"]').click()
        edit=page.locator('#scene-edit')
        expect(edit).to_be_visible(timeout=8000)
        rect=edit.bounding_box()
        x=rect['x']+rect['width']*(640+500)/1280
        y=rect['y']+rect['height']*(360+250)/720
        page.mouse.click(x,y,button='right')
        menu=page.locator('#scene-context-menu')
        expect(menu).to_be_visible()
        expect(menu).to_contain_text('画像を配置')
        expect(menu).to_contain_text('スライス画像を配置')
        expect(menu).to_contain_text('アニメーションを配置')
        menu.get_by_role('menuitem',name='画像を配置',exact=True).click()
        expect(page.locator('#new-name')).to_be_visible()
        page.locator('#new-name').fill('placed_by_context')
        page.locator('#modal-host [data-action=submit]').click()
        page.wait_for_function("() => !!state.doc?.data?.assets?.ui?.image?.placed_by_context")
        inserted=page.evaluate("() => state.doc.data.assets.ui.image.placed_by_context")
        assert abs(inserted['px']-500)<=3, inserted
        assert abs(inserted['py']+250)<=3, inserted
        assert page.evaluate('state.dirty')
        # Right click an existing asset and duplicate it without using the inspector.
        rect=edit.bounding_box()
        x=rect['x']+rect['width']/2
        y=rect['y']+rect['height']/2
        page.mouse.click(x,y,button='right')
        menu=page.locator('#scene-context-menu')
        expect(menu).to_contain_text('選択：under')
        menu.get_by_role('menuitem',name='複製').click()
        expect(page.locator('#modal-value')).to_be_visible()
        page.locator('#modal-value').fill('duplicate_from_context')
        page.locator('#modal-host [data-action=submit]').click()
        page.wait_for_function("() => !!state.doc?.data?.assets?.ui?.image?.duplicate_from_context")
        assert not errors,errors
        assert not requests,requests
    finally:
        browser.close();pw.stop();native._close()

@pytest.mark.browser
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_scene_context_menu_escape_does_not_change_data(tmp_path):
    from playwright.sync_api import expect
    scene=create_scene(tmp_path)
    target=tmp_path/'out/scene/test.json';target.parent.mkdir(parents=True)
    target.write_text(json.dumps(scene,ensure_ascii=False),encoding='utf8')
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/test.json"]').click()
        page.locator('#scene-edit').click(button='right',position={'x':60,'y':70})
        expect(page.locator('#scene-context-menu')).to_be_visible()
        page.keyboard.press('Escape')
        expect(page.locator('#scene-context-menu')).to_have_count(0)
        assert not page.evaluate('state.dirty')
        assert not errors,errors
        assert not requests,requests
    finally:
        browser.close();pw.stop();native._close()

@pytest.mark.browser
@pytest.mark.skipif(not CHROME,reason='Chromiumがありません')
def test_scene_context_menu_creates_exclusive_toggle_group(tmp_path):
    """The original right-click workflow can add multiple mutually exclusive switches."""
    from playwright.sync_api import expect
    scene=create_scene(tmp_path)
    target=tmp_path/'out/scene/test.json';target.parent.mkdir(parents=True)
    target.write_text(json.dumps(scene,ensure_ascii=False),encoding='utf8')
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/test.json"]').click()
        page.locator('#scene-edit').click(button='right',position={'x':30,'y':30})
        page.locator('#scene-context-menu').get_by_role('menuitem',name='排他トグルを配置（2個以上）').click()
        expect(page.locator('#exclusive-count')).to_have_value('2')
        page.locator('#exclusive-name').fill('new_switch')
        page.locator('#modal-host [data-action=submit]').click()
        page.wait_for_function("() => !!state.doc?.data?.assets?.ui?.['toggle button']?.new_switch_1")
        saved=page.evaluate("""() => [1,2].map(i => state.doc.data.assets.ui['toggle button']['new_switch_'+i])""")
        assert [x['default'] for x in saved]==['on','off']
        assert saved[0]['group']==saved[1]['group']
        assert saved[1]['px']>saved[0]['px']
        assert not errors,errors
        assert not requests,requests
    finally:browser.close();pw.stop();native._close()
