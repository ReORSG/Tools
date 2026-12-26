"""Feature-level regression coverage for the expanded WebView migration.

Synthetic files do not represent verified game assets. All paths stay local.
"""
from __future__ import annotations

from browser_support import chromium_path
import json
import re
from pathlib import Path
import pytest
from server.native_bridge import NativeBridge
from server.native_html import build_html
from support import fixture, copy_motion

ROOT = Path(__file__).resolve().parents[1]


@pytest.mark.integration
@pytest.mark.compatibility
def test_viewer_motion_loads_distinct_names_and_pose_geometry(tmp_path):
    bridge = NativeBridge(tmp_path)
    copy_motion(tmp_path)
    data = bridge.request('/api/atlas/open', {'path':'assets/synthetic.ExportJson'})
    assert data['ok'] and data['data']['kind'] == 'motion'
    assert data['data']['armatures']['SyntheticActor']['attack2']['duration'] == 31
    pose = bridge.request('/api/viewer/details?path=assets/synthetic.ExportJson&armature=SyntheticActor&motion=attack2&frame=5')
    assert pose['ok'], pose
    detail=pose['data']
    assert detail['frame']==5 and detail['duration']==31
    assert len(detail['bones'])==2 and len(detail['sprites'])==2
    assert detail['missing_images']==[]
    assert any(b['name']=='head' for b in detail['bones'])
    assert len(detail['alignment']) > 20
    assert not bridge.request('/api/viewer/details?path=assets/synthetic.ExportJson&motion=unknown')['ok']
    assert not bridge.request('/api/viewer/details?path=../outside.ExportJson')['ok']


@pytest.mark.integration
@pytest.mark.compatibility
def test_viewer_lists_source_types_from_assets_only(tmp_path):
    bridge=NativeBridge(tmp_path)
    copy_motion(tmp_path)
    paths=[f['path'] for f in bridge.request('/api/files?kind=viewer')['data']['files']]
    assert 'assets/synthetic.ExportJson' in paths
    assert 'assets/synthetic.plist' in paths
    assert 'assets/synthetic.png' not in paths
    assert not bridge.request('/api/atlas/open', {'path':'out/quest/101.json'})['ok']


@pytest.mark.integration
@pytest.mark.compatibility
def test_scene_scroll_groups_and_transition_validation(tmp_path):
    src=fixture(tmp_path)
    bridge=NativeBridge(tmp_path)
    doc=json.loads(json.dumps(src))
    doc['scroll_groups']={'inventory':{'px':0,'py':0,'width':600,'height':350,
        'scroll_x':False,'scroll_y':True,'members':['ui.image.left']}}
    doc['assets']['ui']['button']['start']['events']=[{'type':'toggle_scroll_group','group':'inventory'}]
    doc['assets']['ui']['button']['start']['transition']={'mode':'normal','scene':'next_scene'}
    result=bridge.request('/api/document/validate',{'tool':'scene','data':doc})
    assert result['ok'],result
    assert result['data']['valid'],result['data']['findings']
    doc['scene']='group_test'  # Scene name and JSON stem must be identical.
    saved=bridge.request('/api/document/save',{'tool':'scene','path':'out/scene/group_test.json','data':doc})
    assert saved['ok'],saved
    loaded=bridge.request('/api/document/open',{'tool':'scene','path':'out/scene/group_test.json'})
    assert loaded['data']['data']['scroll_groups']['inventory']['members']==['ui.image.left']
    invalid=json.loads(json.dumps(doc)); invalid['assets']['ui']['button']['start']['events'][0]['group']='missing'
    checked=bridge.request('/api/document/validate',{'tool':'scene','data':invalid})
    assert not checked['data']['valid']
    assert not bridge.request('/api/document/save',{'tool':'scene','path':'out/scene/invalid.json','data':invalid})['ok']


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_exportjson_play_scrub_bones_and_no_http(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    copy_motion(tmp_path)
    bridge=NativeBridge(tmp_path)
    with pw.sync_playwright() as p:
        browser=p.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1420,'height':840})
            errors=[];network=[]
            page.on('pageerror',lambda e:errors.append(str(e)))
            page.on('request',lambda r:network.append(r.url))
            page.expose_binding('native_request',lambda s,path,data=None:bridge.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=atlas]').click()
            page.locator('[data-file="assets/synthetic.ExportJson"]').click()
            expect(page.locator('#atlas-motion-image')).to_have_attribute('src',re.compile('^data:image/png;'),timeout=12000)
            page.locator('#atlas-motion-select').select_option('attack2')
            page.locator('#atlas-motion-slider').fill('7')
            expect(page.locator('#atlas-motion-frame')).to_have_value('7')
            page.locator('[data-viewer-tab=bones]').click()
            expect(page.locator('#atlas-motion-details')).to_contain_text('head')
            page.locator('[data-viewer-tab=alignment]').click()
            expect(page.locator('#atlas-motion-details')).to_contain_text('基準点')
            page.locator('#atlas-motion-play').click()
            page.wait_for_timeout(160)
            page.locator('#atlas-motion-play').click()
            assert int(page.locator('#atlas-motion-frame').input_value())!=7
            assert not network and not errors,(network,errors)
        finally:
            browser.close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_scene_scroll_group_editor_and_save(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    fixture(tmp_path)
    bridge=NativeBridge(tmp_path)
    with pw.sync_playwright() as p:
        browser=p.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1550,'height':900})
            errors=[];network=[]
            page.on('pageerror',lambda e:errors.append(str(e)))
            page.on('request',lambda r:network.append(r.url))
            page.expose_binding('native_request',lambda src,path,data=None:bridge.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.locator('[data-action=scene-scroll]').click()
            page.locator('#group-name').fill('list_view')
            page.locator('[data-member="ui.image.left"]').check()
            page.locator('#modal-host [data-action=submit]').click()
            page.locator('[data-pick="button/start"]').click()
            page.locator('[data-action=scene-actions]').click()
            page.locator('#scene-add-type').select_option('show_scroll_group')
            page.locator('#scene-action-add').click()
            page.locator('#modal-host [data-action=submit]').click()
            page.locator('[data-action=doc-save]').click()
            page.wait_for_timeout(400)
            saved=json.loads((tmp_path/'out/scene/sample.json').read_text())
            assert saved['scroll_groups']['list_view']['members']==['ui.image.left']
            assert saved['assets']['ui']['button']['start']['events'][0]=={'type':'show_scroll_group','group':'list_view'}
            assert not network and not errors,(network,errors)
        finally:
            browser.close()


@pytest.mark.integration
@pytest.mark.compatibility
def test_quest_catalog_reference_and_precise_drop_batch(tmp_path):
    bridge = NativeBridge(tmp_path)
    source = json.loads((ROOT/'tests/fixtures/quest/101.json').read_text(encoding='utf-8'))
    sprite_dir=tmp_path/'assets/image/character/sprite'
    sprite_dir.mkdir(parents=True)
    for enemy_id in range(9001,9005):
        (sprite_dir/f'mini_{enemy_id}_l.ExportJson').write_text('{}',encoding='utf-8')
    item_csv=tmp_path/'out/data/item/offline_item_master.csv'
    item_csv.parent.mkdir(parents=True)
    item_csv.write_text('ID,Name,IconFileName\n301,Item 301,first.png\n302,Item 302,second.png\n',encoding='utf-8')
    enemy=bridge.request('/api/quest/enemies')
    item=bridge.request('/api/quest/item-master')
    assert enemy['ok'] and len(enemy['data']['entries'])==4
    assert item['ok'] and len(item['data']['items'])==2
    checked=bridge.request('/api/quest/references', {'document':source,'path':'out/quest/101.json'})
    assert checked['ok'],checked
    (sprite_dir/'mini_9001_l.ExportJson').unlink()
    checked = bridge.request('/api/quest/references', {'document':source,'path':'out/quest/101.json'})
    assert any(f['code'] == 'ENEMY_ASSET_NOT_FOUND' and f['severity'] == 'warning' for f in checked['data']['findings'])
    item_csv.write_text('ID,Name,IconFileName\n301, ,first.png\n302,Second,\n', encoding='utf-8')
    assert bridge.request('/api/quest/item-master')['data']['items']['301'] == 'Item #301'
    assert '301, ,first.png' in item_csv.read_text(encoding='utf-8')
    params={'document':source,'scope':'quest','wave':'wave1','item_id':'301','percentage':'75',
            'add_missing':True,'count':'2'}
    preview=bridge.request('/api/quest/drop-batch',params)
    assert preview['ok'] and preview['data']['total']==4,preview
    changed=bridge.request('/api/quest/drop-batch',{**params,'apply':True})
    assert changed['ok'],changed
    data=changed['data']['document']
    assert data['wave1']['placement']['slots']['1']['drop']['301']['probability']==.75
    assert data['wave2']['placement']['slots']['2']['drop']['301']['count']==2
    assert data['wave3']['placement']['candidates'][0]['drop']['301']['count']==2
    assert source['wave1']['placement']['slots']['1']['drop']['301']['probability']==.5


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_motion_2_actor_stage_and_marker_drag(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    copy_motion(tmp_path)
    bridge=NativeBridge(tmp_path)
    with pw.sync_playwright() as p:
        browser=p.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1600,'height':950})
            errors=[];network=[]
            page.on('pageerror',lambda e:errors.append(str(e)))
            page.on('request',lambda r:network.append(r.url))
            page.expose_binding('native_request',lambda src,path,data=None:bridge.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-action=motion-select-asset]').click()
            page.locator('#motion-asset-path').select_option('assets/synthetic.ExportJson')
            page.locator('#modal-host [data-action=submit]').click()
            page.locator('[data-action=motion-defender]').click()
            page.locator('#defender-source').select_option('assets/synthetic.ExportJson')
            page.locator('#modal-host [data-action=submit]').click()
            expect(page.locator('#motion-stage')).to_be_visible()
            expect(page.locator('#motion-defender-label')).to_contain_text('synthetic.ExportJson')
            page.locator('[data-action=motion-stage-config]').click()
            page.locator('#layout-ally_origin-0').fill('650')
            page.locator('#modal-host [data-action=submit]').click()
            assert bridge.motion_project['stage_layout']['parameters']['ally_origin'][0]==650
            page.locator('[data-action=motion-add-voice]').click()
            expect(page.locator('#motion-changed')).to_have_text('未反映')
            expect(page.locator('.timeline-marker')).to_have_count(1)
            # A non-positive movement speed must not enter the timeline calculation.
            page.locator('[data-action=motion-custom]').click()
            page.locator('[data-action=motion-add-stage]').click()
            move=page.locator('[data-stage="0"] [data-stage-field=move]')
            if not move.is_checked():
                move.check()
            speed=page.locator('[data-stage="0"] [data-stage-field=speed]')
            original=speed.input_value()
            speed.fill('0');speed.blur()
            assert speed.input_value()==original
            assert page.evaluate('calcMotionIntervals().every(i=>Number.isFinite(i.next))')
            expect(page.locator('#motion-changed')).to_have_text('未反映')
            before=page.evaluate('state.motion.markers[0].when.offset_ticks')
            locator=page.locator('.timeline-marker').first
            box=locator.bounding_box()
            page.mouse.move(box['x']+box['width']/2,box['y']+box['height']/2)
            page.mouse.down()
            page.mouse.move(box['x']+box['width']/2+55,box['y']+box['height']/2,steps=5)
            page.mouse.up()
            after=page.evaluate('state.motion.markers[0].when.offset_ticks')
            assert after>before,(before,after)
            page.locator('#motion-range').focus()
            page.keyboard.press('Home')
            page.keyboard.press('ArrowRight')
            assert page.evaluate('state.motionTick') == 1
            page.keyboard.press('Shift+ArrowRight')
            assert page.evaluate('state.motionTick') == min(11, int(page.locator('#motion-range').get_attribute('max')))
            page.locator('[data-action=motion-play]').click()
            page.keyboard.press('ArrowLeft')
            tick = page.evaluate('state.motionTick')
            page.wait_for_timeout(120)
            assert page.evaluate('state.motionTick') == tick
            assert not page.evaluate('state.motionPlaying')
            assert not network and not errors,(network,errors)
        finally:
            browser.close()


@pytest.mark.integration
@pytest.mark.compatibility
def test_viewer_diagnostic_render_flags_are_preview_only(tmp_path):
    bridge=NativeBridge(tmp_path)
    copy_motion(tmp_path)
    base='/api/viewer/frame?path=assets/synthetic.ExportJson&armature=SyntheticActor&motion=attack&frame=3'
    original=bridge.request(base)
    with_bounds=bridge.request(base+'&bounds=1&uv_x=1&hair=front')
    assert original['ok'] and with_bounds['ok']
    assert original['data'].startswith('data:image/png;base64,')
    assert original['data']!=with_bounds['data']
    assert not bridge.request(base+'&hair=unknown')['ok']
    assert not bridge.request(base+'&bounds=yes')['ok']
    assert not bridge.request(base+'&frame=-1')['ok']
