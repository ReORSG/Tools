"""Regressions found by comparing the original authoring tools with v0.2.8.

All fixtures are synthetic; none assert Windows WebView2 or game-runtime parity.
"""
from __future__ import annotations

import base64
import json
from pathlib import Path

import pytest

from server.native_bridge import NativeBridge
from server.scene_features import validate_interactions
from support import fixture
from support import CHROME, create_scene, open_browser, canvas_xy
from support import copy_motion


@pytest.mark.integration
@pytest.mark.compatibility
def test_scene_exclusive_group_requires_exactly_one_on(tmp_path):
    document = create_scene(tmp_path)
    assert not validate_interactions(document)
    toggles = document['assets']['ui']['toggle button']
    toggles['left']['default'] = 'off'
    assert any('初期ON' in issue['message'] for issue in validate_interactions(document))
    toggles['left']['default'] = 'on'
    toggles['right']['default'] = 'on'
    assert any('初期ON' in issue['message'] for issue in validate_interactions(document))
    del toggles['right']
    assert any('2個以上' in issue['message'] for issue in validate_interactions(document))


@pytest.mark.integration
@pytest.mark.compatibility
def test_scene_animation_se_reference_is_validated(tmp_path):
    document = create_scene(tmp_path)
    document['assets']['animation']['fx'] = {
        'file': './assets/synthetic.ExportJson', 'key':'attack2',
        'px':0,'py':0,'sx':1,'sy':1,'rotate':0,'se':'unregistered'
    }
    assert any('再生開始SE' in issue['message'] for issue in validate_interactions(document))
    document['assets']['se']['unregistered'] = {'file': './assets/button.wav'}
    assert not validate_interactions(document)


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_scene_clipboard_layer_drag_and_undo(tmp_path):
    from playwright.sync_api import expect
    fixture(tmp_path)
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/sample.json"]').click()
        expect(page.locator('[data-pick="image/left"]')).to_be_visible()
        page.locator('[data-pick="image/left"]').click()
        page.locator('#scene-edit').focus()
        page.keyboard.press('Control+c')
        page.keyboard.press('Control+v')
        expect(page.locator('[data-pick="image/left_2"]')).to_be_visible()
        assert page.evaluate('state.doc.data.assets.ui.image.left_2.px') == -268
        # Per the original implementation, copies preserve UV but avoid duplicate resources.
        assert page.evaluate('state.doc.data.assets.ui.image.left_2.uv.u1') == .5
        page.locator('[data-scene-row="image/left_2"]').drag_to(page.locator('[data-scene-row="image/left"]'))
        assert page.evaluate('state.doc.data.asset_order.indexOf("ui.image.left_2")') == 0
        page.locator('#scene-edit').focus()
        page.keyboard.press('Control+z')
        assert page.evaluate('state.doc.data.asset_order.indexOf("ui.image.left_2")') == 4
        page.keyboard.press('Control+z')
        assert page.evaluate('!("left_2" in state.doc.data.assets.ui.image)')
        assert not errors,errors
        assert not requests,requests
    finally:
        browser.close();pw.stop();native._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_scene_scroll_layer_order_and_numeric_bounds(tmp_path):
    from playwright.sync_api import expect
    scene=create_scene(tmp_path)
    scene['asset_order']=['ui.image.scrolled','ui.image.over','ui.image.scrolled_far'] + [
        ref for ref in scene['asset_order'] if ref not in ('ui.image.scrolled','ui.image.over','ui.image.scrolled_far')]
    path=tmp_path/'out/scene/test.json';path.parent.mkdir(parents=True)
    path.write_text(json.dumps(scene,ensure_ascii=False),encoding='utf8')
    native,pw,browser,page,errors,_=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/test.json"]').click()
        expect(page.locator('#scene-preview')).to_be_visible()
        page.wait_for_function('() => SceneStudio.scrollLimits("list").y[1] > 0')
        assert page.evaluate('SceneStudio.previewOrder().slice(0,3)')==scene['asset_order'][:3]
        limits=page.evaluate('SceneStudio.scrollLimits("list")')
        assert limits['x']==[0,0]
        assert limits['y'][0]<=0 and limits['y'][1]>0
        x,y=canvas_xy(page,0,200)
        # Current source-compatible behavior scrolls with the mouse wheel;
        # pointer dragging is reserved for clicking the contents.
        page.mouse.move(x,y);page.mouse.wheel(0,-120)
        page.wait_for_function('() => SceneStudio.previewState().scroll.list?.y > 0')
        got=page.evaluate('SceneStudio.previewState().scroll.list.y')
        assert 0 < got <= limits['y'][1]
        page.mouse.down();page.mouse.move(x,y-100,steps=5);page.mouse.up()
        assert page.evaluate('SceneStudio.previewState().scroll.list.y') == got
        assert not errors,errors
    finally:
        browser.close();pw.stop();native._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_quest_wave_delete_renumbers_without_losing_status(tmp_path):
    from playwright.sync_api import expect
    fixture_source=Path(__file__).resolve().parent/'fixtures/quest/101.json'
    dst=tmp_path/'out/quest/101.json';dst.parent.mkdir(parents=True)
    data=json.loads(fixture_source.read_text(encoding='utf-8'))
    dst.write_text(json.dumps(data,ensure_ascii=False),encoding='utf8')
    native,pw,browser,page,errors,_=open_browser(tmp_path)
    try:
        page.locator('[data-route=quest]').click()
        page.locator('[data-file="out/quest/101.json"]').click()
        page.locator('#quest-wave').select_option('wave2')
        page.locator('[data-action=quest-delete-wave]').click()
        expect(page.locator('#modal-host [data-action=submit]')).to_be_visible()
        page.locator('#modal-host [data-action=submit]').click()
        document=page.evaluate('state.doc.data')
        assert 'wave3' not in document
        assert document['wave2']==data['wave3']
        assert document['enemy_status']==data['enemy_status']
        assert not errors,errors
    finally:
        browser.close();pw.stop();native._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_viewer_can_hide_bone_without_modifying_source(tmp_path):
    from playwright.sync_api import expect
    copy_motion(tmp_path)
    original=(tmp_path/'assets/synthetic.ExportJson').read_bytes()
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=atlas]').click()
        page.locator('[data-file="assets/synthetic.ExportJson"]').click()
        expect(page.locator('#atlas-motion-image')).to_have_attribute('src',__import__('re').compile('^data:image/png;'),timeout=12000)
        page.locator('[data-viewer-tab=bones]').click()
        expect(page.locator('[data-bone-visible="head"]')).to_be_visible()
        before=page.locator('#atlas-motion-image').get_attribute('src')
        page.locator('[data-bone-visible="head"]').uncheck()
        expect(page.locator('#atlas-bone-hidden-count')).to_contain_text('1 Bone非表示')
        page.wait_for_function('(before) => document.querySelector("#atlas-motion-image")?.src !== before',arg=before, timeout=12000)
        page.locator('#atlas-bone-search').fill('head')
        expect(page.locator('[data-bone-visible]:visible')).to_have_count(1)
        page.locator('#atlas-bone-show-all').click()
        expect(page.locator('#atlas-bone-hidden-count')).to_be_empty()
        assert (tmp_path/'assets/synthetic.ExportJson').read_bytes()==original
        assert not errors,errors
        assert not requests,requests
    finally:
        browser.close();pw.stop();native._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_scene_create_animation_selects_real_motion(tmp_path):
    from playwright.sync_api import expect
    fixture(tmp_path)
    copy_motion(tmp_path)
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/sample.json"]').click()
        page.locator('#scene-new-group').select_option('animation')
        page.locator('[data-action=scene-add]').click()
        expect(page.locator('#new-motion')).to_have_count(1)
        page.locator('#new-file').select_option('assets/synthetic.ExportJson')
        expect(page.locator('#new-motion option[value="attack2"]')).to_have_count(1,timeout=8000)
        page.locator('#new-motion').select_option('attack2')
        page.locator('#modal-host [data-action=submit]').click()
        assert page.evaluate('state.doc.data.assets.animation.new_animation.key')=='attack2'
        assert not errors,errors
        assert not requests,requests
    finally:
        browser.close();pw.stop();native._close()

@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_scene_toggle_show_event_selects_source_and_event_order(tmp_path):
    """An event's selected material and order must survive the inspector save."""
    from playwright.sync_api import expect
    fixture(tmp_path)
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/sample.json"]').click()
        page.locator('[data-pick="toggle button/switch"]').click()
        page.locator('[data-action=scene-actions]').click()
        page.locator('#scene-add-type').select_option('show')
        expect(page.locator('#scene-event-file option[value="assets/window.png"]')).to_have_count(1)
        page.locator('#scene-event-file').select_option('assets/window.png')
        page.locator('#scene-action-add').click()
        expect(page.locator('#scene-action-list [data-remove]')).to_have_count(1)
        page.locator('#scene-add-type').select_option('hide')
        page.locator('#scene-add-target').select_option('ui.image.left')
        page.locator('#scene-action-add').click()
        expect(page.locator('#scene-action-list [data-remove]')).to_have_count(2)
        page.locator('[data-event-move="1,-1"]').click()
        page.locator('#modal-host [data-action=submit]').click()
        events=page.evaluate('state.doc.data.assets.ui["toggle button"].switch.events')
        assert [x['type'] for x in events]==['hide','show']
        assert events[1]['asset']['data']['file']=='./assets/window.png'
        assert not errors,errors
        assert not requests,requests
    finally:
        browser.close();pw.stop();native._close()

@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_scene_scroll_group_rename_and_delete_repair_events(tmp_path):
    """Renaming/deleting an authored viewport must repair event references."""
    from playwright.sync_api import expect
    scene=create_scene(tmp_path)
    scene['assets']['ui']['button']['sound']['events']=[{'type':'show_scroll_group','group':'list'}]
    scene['scroll_groups']['other'] = {**scene['scroll_groups']['list'], 'members': []}
    destination=tmp_path/'out/scene/test.json'
    destination.parent.mkdir(parents=True,exist_ok=True)
    destination.write_text(json.dumps(scene,ensure_ascii=False),encoding='utf-8')
    native,pw,browser,page,errors,_=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/test.json"]').click()
        page.locator('[data-action=scene-scroll]').click()
        page.locator('#group-name').fill('gallery')
        page.locator('#modal-host [data-action=submit]').click()
        state_after=page.evaluate('state.doc.data')
        assert list(state_after['scroll_groups']) == ['gallery','other']
        assert state_after['assets']['ui']['button']['sound']['events'][0]['group']=='gallery'
        page.locator('[data-action=scene-scroll]').click()
        page.locator('[data-action=group-remove]').click()
        state_after=page.evaluate('state.doc.data')
        assert list(state_after['scroll_groups']) == ['other']
        assert not state_after['assets']['ui']['button']['sound'].get('events')
        assert not errors,errors
    finally:
        browser.close();pw.stop();native._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_scene_widget_conversion_preserves_references_and_repairs_toggle_groups(tmp_path):
    from playwright.sync_api import expect
    from server.bridge import validate_scene
    from copy import deepcopy
    scene = create_scene(tmp_path)
    ui = scene['assets']['ui']
    scene['asset_order'].append('ui.image.scrolled_far')
    button = ui['button']['sound']
    button.update({'flip_x': True, 'flip_y': True, 'sx': 1.5, 'sy': .75, 'rotate': .25,
                   'transition': {'mode': 'normal', 'scene': 'home'},
                   'events': [{'type': 'show_scroll_group', 'group': 'list'},
                              {'type': 'hide_scroll_group', 'group': 'list'}]})
    scene['scroll_groups']['buttons'] = {'px':0, 'py':-200, 'width':300, 'height':100,
                                        'scroll_x':False, 'scroll_y':True,
                                        'members':['ui.button.sound']}
    scene['critical'] = ['ui.button.sound']
    scene['prefetch'] = ['ui.button.sound', 'ui.toggle button.left']
    ui['toggle button']['right']['events'] = [{'type':'hide', 'target':'ui.button.sound'},
                                              {'type':'hide', 'target':'ui.toggle button.left'}]
    ui['toggle button']['left']['events'] = [{'type':'show', 'asset':{
        'group':'image','name':'popup','layer':6,'data':deepcopy(ui['image']['under']),
        'critical':False,'prefetch':False}}]
    ui['toggle button']['right']['events'].append({'type':'show', 'asset':{
        'group':'image','name':'popup_right','layer':8,'data':deepcopy(ui['image']['over']),
        'critical':False,'prefetch':False}})
    original = deepcopy(scene)
    assert not validate_scene(scene)
    path = tmp_path/'out/scene/test.json'
    path.parent.mkdir(parents=True)
    path.write_text(json.dumps(scene, ensure_ascii=False), encoding='utf8')
    native,pw,browser,page,errors,requests = open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/test.json"]').click()
        dialog=page.locator('#modal-host .dialog')
        def read(): return page.evaluate('state.doc.data')
        def pick(group,name): page.locator(f'[data-pick="{group}/{name}"]').click()
        def convert(destination, variant=None):
            page.locator(f'[data-scene-convert="{destination}"]').click()
            expect(dialog).to_be_visible()
            if variant: page.locator('#scene-convert-state').select_option(variant)
            dialog.locator('[data-action=submit]').click()
            expect(dialog).to_have_count(0)
        page.locator('[data-scroll-expand="buttons"]').click()
        pick('button','sound')
        page.locator('[data-scene-row="button/sound"]').click(button='right')
        page.locator('#scene-context-menu').get_by_role('menuitem',name='トグルボタンへ変更').click()
        expect(dialog).to_contain_text('シーン遷移')
        expect(dialog).to_contain_text('トグルに非対応のスクロールイベント 1件')
        dialog.locator('[data-action=cancel]').click()
        assert read()==original and page.evaluate('state.history.length')==0
        convert('toggle button')
        result=read(); converted=result['assets']['ui']['toggle button']['sound']
        assert 'sound' not in result['assets']['ui']['button']
        assert converted['state']=={'off':button['state']['idle'],'on':button['state']['on push']}
        for key in ('px','py','sx','sy','rotate','flip_x','flip_y','se'): assert converted[key]==button[key]
        assert converted['default']=='off' and 'transition' not in converted
        assert converted['events']==[button['events'][0]]
        new_ref='ui.toggle button.sound'
        assert result['asset_order'][original['asset_order'].index('ui.button.sound')]==new_ref
        assert result['critical']==[new_ref] and result['prefetch'][0]==new_ref
        assert result['scroll_groups']['buttons']['members']==[new_ref]
        assert result['assets']['ui']['toggle button']['right']['events'][0]['target']==new_ref
        assert page.evaluate('SceneStudio.selection()')==['toggle button/sound']
        assert not validate_scene(result)
        page.locator('[data-action=doc-undo]').click()
        assert read()==original
        page.locator('[data-action=doc-redo]').click()
        assert read()==result and page.evaluate('SceneStudio.selection()')==['toggle button/sound']
        convert('button')
        back=read()['assets']['ui']['button']['sound']
        assert back['state']==button['state'] and back['se']=='click' and 'events' not in back
        assert not validate_scene(read())
        pick('toggle button','left')
        page.locator('[data-scene-convert="image"]').click()
        expect(dialog).to_contain_text('追加表示アセット')
        expect(dialog).to_contain_text('排他グループ')
        dialog.locator('[data-action=cancel]').click()
        assert 'left' in read()['assets']['ui']['toggle button']
        convert('image','on')
        result=read()
        assert result['assets']['ui']['image']['left']['file']=='./assets/two.png'
        assert 'group' not in result['assets']['ui']['toggle button']['right']
        assert 'events' not in result['assets']['ui']['image']['left']
        assert result['assets']['ui']['toggle button']['right']['events'][1]['target']=='ui.image.left'
        assert result['assets']['ui']['toggle button']['right']['events'][2]['asset']['layer']==7
        assert 'ui.image.left' in result['prefetch'] and not validate_scene(result)
        pick('button','sound')
        convert('image','idle')
        assert read()['assets']['ui']['image']['sound']['file']=='./assets/one.png'
        page.locator('[data-action=doc-undo]').click()
        convert('image','on push')
        result=read(); item=result['assets']['ui']['image']['sound']
        assert item['file']=='./assets/two.png' and 'se' not in item and 'state' not in item
        assert result['scroll_groups']['buttons']['members']==['ui.image.sound']
        assert not validate_scene(result)
        page.locator('[data-action=doc-save]').click()
        expect(page.locator('#scene-save-status')).to_have_text('保存済み')
        assert json.loads(path.read_text(encoding='utf8'))==result
        assert not errors,errors
        assert not requests,requests
    finally:
        browser.close();pw.stop();native._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_scene_image_conversion_edits_png_and_plist_states_before_commit(tmp_path):
    from playwright.sync_api import expect
    from server.bridge import validate_scene
    from copy import deepcopy
    import re
    scene=fixture(tmp_path)
    copy_motion(tmp_path)
    source={'type':'plist_sprite','plist':'./assets/synthetic.plist',
            'sprite':'synthetic_body.png','texture':'external'}
    ui=scene['assets']['ui']
    image={'source':source,'px':-150,'py':100,'sx':.5,'sy':.5,'rotate':.3,'flip_y':True}
    ui['image']['atlas']=deepcopy(image)
    ui['image']['iso']={'file':'./assets/ui.png','px':0,'py':0,'sx':1,'sy':1,'rotate':0,
                        'isometric':{'x':0,'y':0,'z':0,'tile_width':128,'tile_height':64,'snap':False}}
    ui['image']['start']=deepcopy(ui['image']['left'])
    ui['image']['start'].update(px=400,py=220)
    scene['asset_order']+=['ui.image.atlas','ui.image.iso','ui.image.start']
    path=tmp_path/'out/scene/sample.json'
    path.write_text(json.dumps(scene,ensure_ascii=False),encoding='utf8')
    original=deepcopy(scene)
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/sample.json"]').click()
        dialog=page.locator('#modal-host .dialog')
        def read(): return page.evaluate('state.doc.data')
        def pick(group,name): page.locator(f'[data-pick="{group}/{name}"]').click()
        def start(destination):
            page.locator(f'[data-scene-convert="{destination}"]').click()
            expect(dialog).to_be_visible()
        def apply():
            dialog.locator('[data-action=submit]').click()
            expect(dialog).to_have_count(0)
        pick('image','start')
        page.locator('[data-scene-convert="button"]').click()
        assert read()==original
        expect(dialog).to_contain_text('同名の要素')
        dialog.locator('[data-action=submit]').click()
        expect(dialog).to_have_count(0)
        pick('image','iso')
        start('button')
        expect(dialog).to_contain_text('等角座標設定')
        dialog.locator('[data-action=cancel]').click()
        assert read()==original
        pick('image','left')
        edit=page.locator('#scene-edit');rect=edit.bounding_box()
        page.mouse.click(rect['x']+rect['width']*(640-300)/1280,rect['y']+rect['height']*(360-20)/720,button='right')
        page.locator('#scene-context-menu').get_by_role('menuitem',name='画像からボタンへ変更').click()
        expect(dialog).to_be_visible()
        expect(page.locator('#source-image-size')).to_contain_text('120 × 60')
        page.locator('[data-source-state="on push"]').click()
        expect(page.locator('#source-image-size')).to_contain_text('120 × 60')
        page.locator('#source-uv-reset').click()
        expect(page.locator('#source-u1')).to_have_value('1')
        apply()
        result=read();converted=result['assets']['ui']['button']['left']
        assert converted['state']['idle']['uv']==ui['image']['left']['uv']
        assert converted['state']['on push']['uv']=={'u0':0,'v0':0,'u1':1,'v1':1}
        assert 'file' not in converted and 'uv' not in converted
        for key in ('px','py','sx','sy','rotate'): assert converted[key]==ui['image']['left'][key]
        assert 'ui.button.left' in result['critical'] and not validate_scene(result)
        pick('image','atlas')
        start('toggle button')
        expect(page.locator('#source-sprite')).to_have_value('synthetic_body.png')
        expect(page.locator('#source-atlas-preview-image')).to_have_attribute('src',re.compile('^data:image/png;'))
        page.locator('#source-variant').select_option('on')
        expect(page.locator('#source-sprite')).to_have_value('synthetic_body.png')
        apply()
        result=read();toggle=result['assets']['ui']['toggle button']['atlas']
        assert toggle['state']=={'off':{'source':source},'on':{'source':source}}
        assert toggle['default']=='off' and toggle['flip_y'] is True and not validate_scene(result)
        start('image');page.locator('#scene-convert-state').select_option('off')
        expect(page.locator('#scene-convert-preview')).to_have_attribute('src',re.compile('^data:image/png;'))
        apply()
        assert read()['assets']['ui']['image']['atlas']==image
        page.locator('[data-action=doc-undo]').click()
        start('button');apply()
        assert read()['assets']['ui']['button']['atlas']['state']=={'idle':{'source':source},'on push':{'source':source}}
        start('image');page.locator('#scene-convert-state').select_option('on push');apply()
        assert read()['assets']['ui']['image']['atlas']==image and not validate_scene(read())
        assert not any(p.name.casefold() in {'scene_generated','.scene_generated'} for p in (tmp_path/'assets').rglob('*'))
        assert not errors,errors
        assert not requests,requests
    finally:
        browser.close();pw.stop();native._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_scene_image_to_nineslice_conversion(tmp_path):
    from copy import deepcopy
    from playwright.sync_api import expect
    scene=fixture(tmp_path)
    source=scene['assets']['ui']['image']['left']
    source.update(flip_x=True,flip_y=True)
    scene['prefetch']=['ui.image.left']
    scene['scroll_groups']={'list':{'px':-300,'py':20,'width':240,'height':180,
        'scroll_x':False,'scroll_y':True,'members':['ui.image.left']}}
    scene['assets']['ui']['toggle button']['switch']['events']=[{'type':'hide','target':'ui.image.left'}]
    original=deepcopy(scene)
    path=tmp_path/'out/scene/sample.json'
    path.write_text(json.dumps(scene),encoding='utf8')
    image_path=tmp_path/'assets/ui.png'; before=image_path.read_bytes()
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/sample.json"]').click()
        page.locator('[data-scroll-expand="list"]').click()
        page.locator('[data-pick="image/left"]').click()
        dialog=page.locator('#modal-host .dialog')
        read=lambda:page.evaluate('state.doc.data')
        page.locator('[data-scene-row="image/left"]').click(button='right')
        page.locator('#scene-context-menu').get_by_role('menuitem',name='画像からスライス画像へ変換').click()
        expect(dialog).to_contain_text('元画像 60 × 60 px')
        expect(page.locator('#nine-width')).to_have_value('60')
        expect(page.locator('#nine-height')).to_have_value('60')
        expect(page.locator('#nine-result-size')).to_contain_text('120 × 120')
        expect(page.locator('#nine-fill')).to_have_value('repeat')
        dialog.locator('[data-action=cancel]').click()
        assert read()==original and page.evaluate('state.history.length')==0
        page.locator('[data-scene-convert="window"]').click()
        expect(dialog).to_be_visible()
        page.locator('#nine-left').fill('59')
        expect(dialog.locator('[data-action=submit]')).to_be_disabled()
        assert read()==original
        for key,value in {'left':5,'right':7,'top':6,'bottom':8,'width':100,'height':80}.items():
            page.locator('#nine-'+key).fill(str(value))
        page.locator('#nine-fill').select_option('stretch')
        expect(page.locator('#nine-result-size')).to_contain_text('200 × 160')
        dialog.locator('[data-action=submit]').click()
        expect(dialog).to_have_count(0)
        result=read(); ui=result['assets']['ui']; converted=ui['window']['left']
        assert 'left' not in ui['image']
        for key,value in source.items(): assert converted[key]==value
        assert converted['size']=={'width':100,'height':80}
        assert converted['slice']=={'left':5,'right':7,'top':6,'bottom':8}
        assert converted['fill']=='stretch' and converted['alpha']=='source'
        ref='ui.window.left'
        assert result['asset_order']==[ref if x=='ui.image.left' else x for x in original['asset_order']]
        assert result['critical']==result['prefetch']==[ref]
        assert result['scroll_groups']['list']['members']==[ref]
        assert ui['toggle button']['switch']['events'][0]['target']==ref
        assert page.evaluate('SceneStudio.selection()')==['window/left']
        assert native.request('/api/document/validate',{'tool':'scene','data':result})['data']['valid']
        page.locator('[data-action=doc-undo]').click(); assert read()==original
        page.locator('[data-action=doc-redo]').click(); assert read()==result
        assert page.evaluate('SceneStudio.selection()')==['window/left']
        page.locator('[data-action=doc-save]').click()
        expect(page.locator('#scene-save-status')).to_have_text('保存済み')
        assert json.loads(path.read_text())==result
        assert image_path.read_bytes()==before
        assert not errors,errors
        assert not requests,requests
    finally:
        browser.close();pw.stop();native._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_scene_image_to_nineslice_restrictions(tmp_path):
    from copy import deepcopy
    from playwright.sync_api import expect
    scene=fixture(tmp_path);copy_motion(tmp_path)
    ui=scene['assets']['ui']
    base=deepcopy(ui['image']['left'])
    ui['image']['frame']=deepcopy(base)
    ui['image']['tiny']={**base,'uv':{'u0':0,'v0':0,'u1':.01,'v1':1}}
    ui['image']['atlas']={'source':{'type':'plist_sprite','plist':'./assets/synthetic.plist',
        'sprite':'synthetic_body.png','texture':'external'},'px':0,'py':0,'sx':1,'sy':1,'rotate':0}
    ui['image']['iso']={'file':'./assets/ui.png','px':0,'py':0,'sx':1,'sy':1,'rotate':0,
        'isometric':{'x':0,'y':0,'z':0,'tile_width':128,'tile_height':64,'snap':False}}
    scene['asset_order']+=['ui.image.'+key for key in ('frame','tiny','atlas','iso')]
    path=tmp_path/'out/scene/sample.json';path.write_text(json.dumps(scene),encoding='utf8')
    original=deepcopy(scene)
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/sample.json"]').click()
        dialog=page.locator('#modal-host .dialog')
        def start(name):
            page.locator(f'[data-pick="image/{name}"]').click()
            page.locator('[data-scene-convert="window"]').click()
        start('frame');expect(dialog).to_contain_text('同名の要素')
        dialog.locator('[data-action=submit]').click()
        # A 1px-wide image cannot use nine/horizontal slicing but is valid vertically.
        start('tiny');expect(page.locator('#nine-slice-mode')).to_have_value('vertical')
        expect(page.locator('#nine-left')).not_to_be_visible()
        expect(dialog.locator('[data-action=submit]')).to_be_enabled()
        dialog.locator('[data-action=submit]').click();expect(dialog).to_have_count(0)
        record=page.evaluate('state.doc.data.assets.ui.window.tiny')
        assert record['slice_mode']=='vertical' and record['slice']['left']==record['slice']['right']==0
        page.locator('[data-action=doc-undo]').click()
        assert page.evaluate('state.doc.data')==original
        start('atlas');expect(dialog).to_contain_text('plist素材は通常画像に差し替えて')
        dialog.locator('[data-action=submit]').click()
        assert page.evaluate('state.doc.data')==original
        start('iso');expect(dialog).to_contain_text('等角座標設定')
        dialog.locator('[data-action=cancel]').click()
        assert page.evaluate('state.doc.data')==original
        start('iso');expect(dialog).to_be_visible()
        dialog.locator('[data-action=submit]').click();expect(dialog).to_have_count(0)
        record=page.evaluate('state.doc.data.assets.ui.window.iso')
        assert 'isometric' not in record and record['size']=={'width':120,'height':60}
        assert (record['px'],record['py'])==(0,0)
        assert not errors,errors
    finally:
        browser.close();pw.stop();native._close()
