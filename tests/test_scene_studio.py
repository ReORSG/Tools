"""Browser and local raster migration tests for the Scene v2 editor."""
from __future__ import annotations

from browser_support import chromium_path
import json
import re
from pathlib import Path

import pytest
from PIL import Image
from server.native_bridge import NativeBridge
from server.scene_migration import upgrade_scene
from server.scene_render import scene_image
from server.storage import StorageError
from support import fixture, unpack_image
from server.native_html import build_html


@pytest.mark.integration
def test_v1_scene_migration_uses_registry_order_and_preserves_data():
    legacy = {
        'version': 1,
        'scene': 'title',
        'assets': {'ui': {'image': {'zebra': {'px': 2}, 'alpha': {}}, 'button': {'start': {}}}},
        'metadata': {'note': '日本語'},
    }
    updated, changed = upgrade_scene(legacy)

    assert changed and updated['version'] == 2
    assert updated['asset_order'] == ['ui.image.zebra', 'ui.image.alpha', 'ui.button.start']
    assert updated['assets']['ui']['image'] == legacy['assets']['ui']['image']
    assert updated['metadata'] == legacy['metadata']
    assert legacy['version'] == 1 and 'asset_order' not in legacy
    assert upgrade_scene(updated) == (updated, False)
    source = json.dumps(legacy, ensure_ascii=False).encode('utf-8-sig')
    reopened = json.loads(json.dumps(legacy, sort_keys=True))
    assert list(reopened['assets']['ui']['image']) == ['alpha', 'zebra']
    assert upgrade_scene(reopened, original_json=source) == (updated, True)

    with pytest.raises(ValueError, match='image'):
        upgrade_scene({'version': 1, 'assets': {'ui': {'image': [], 'button': {}}}})



@pytest.mark.integration
def test_scene_exact_sprite_crop_and_states(tmp_path):
    doc=fixture(tmp_path)
    source=doc['assets']['ui']
    left=scene_image(tmp_path,'image',source['image']['left'])
    assert left['width']==60 and left['height']==60
    assert unpack_image(left).getpixel((2,2))==(40,210,100,255)
    off=scene_image(tmp_path,'toggle button',source['toggle button']['switch'],'normal')
    on=scene_image(tmp_path,'toggle button',source['toggle button']['switch'],'active')
    assert unpack_image(off).getpixel((5,5))==(40,210,100,255)
    assert unpack_image(on).getpixel((5,5))==(230,60,60,255)


@pytest.mark.integration
def test_scene_window_preserves_intrinsic_size_and_rgba(tmp_path):
    doc=fixture(tmp_path)
    result=scene_image(tmp_path,'window',doc['assets']['ui']['window']['frame'])
    img=unpack_image(result)
    assert img.size==(220,100)
    assert img.getpixel((0,0))==(30,30,220,255)
    assert img.getpixel((110,50))==(255,200,30,180)
    # All corner pixels and the fixed border thickness must survive both
    # size and scale changes; repeat also preserves the edge pattern.
    record=doc['assets']['ui']['window']['frame']
    source=Image.new('RGBA',(24,24))
    for y in range(24):
        for x in range(24):
            source.putpixel((x,y),(x*10,y*10,50,255 if x<7 else 180))
    source.save(tmp_path/'assets/window.png')
    for mode in ('repeat','stretch'):
        record.update(fill=mode,sx=1.5,sy=2,size={'width':120,'height':50},slice={'left':7,'right':5,'top':6,'bottom':8})
        raster=unpack_image(scene_image(tmp_path,'window',record))
        assert raster.size==(180,100)
        for x,y,sw,sh,dx,dy in ((0,0,7,6,0,0),(19,0,5,6,175,0),(0,16,7,8,0,92),(19,16,5,8,175,92)):
            assert raster.crop((dx,dy,dx+sw,dy+sh)).tobytes()==source.crop((x,y,x+sw,y+sh)).tobytes()
        if mode=='repeat':
            assert raster.getpixel((7,2))==raster.getpixel((19,2))==source.getpixel((7,2))
            assert raster.getpixel((1,6))==raster.getpixel((1,16))==source.getpixel((1,6))
        assert raster.getpixel((0,99))==source.getpixel((0,23))
    record['sx']=0.02
    with pytest.raises(ValueError,match='中央領域'):
        scene_image(tmp_path,'window',record)



@pytest.mark.integration
def test_scene_rejects_outside_paths_and_invalid_uv(tmp_path):
    fixture(tmp_path)
    # An existing file outside assets must be rejected for traversal, not absence.
    Image.new('RGBA', (2, 2)).save(tmp_path / 'outside.png')
    with pytest.raises(StorageError, match='素材Rootの外'):
        scene_image(tmp_path,'image',{'file':'./assets/../outside.png'})
    with pytest.raises(ValueError,match='UV'):
        scene_image(tmp_path,'image',{'file':'./assets/ui.png','uv':{'u0':.9,'v0':0,'u1':.1,'v1':1}})


@pytest.mark.integration
def test_scene_native_bridge_read_save_reopen(tmp_path):
    doc=fixture(tmp_path)
    b=NativeBridge(tmp_path)
    open_result=b.request('/api/document/open',{'tool':'scene','path':'out/scene/sample.json'})
    assert open_result['ok']
    src=b.request('/api/scene/image',{'group':'image','entry':doc['assets']['ui']['image']['left']})
    assert src['ok'] and src['data']['width']==60
    open_result['data']['data']['assets']['ui']['image']['left']['px']=-125
    save=b.request('/api/document/save',{'tool':'scene','path':'out/scene/sample.json','data':open_result['data']['data'],
               'expected_sha256':open_result['data']['sha256'],'overwrite':True})
    assert save['ok'],save
    after=b.request('/api/document/open',{'tool':'scene','path':'out/scene/sample.json'})
    assert after['data']['data']['assets']['ui']['image']['left']['px']==-125
    assert after['data']['data']['assets']['ui']['button']['start']['state']['on push']['uv']['u0']==.5


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_scene_editor_selection_drag_undo_save(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    fixture(tmp_path)
    b=NativeBridge(tmp_path)
    with playwright.sync_playwright() as pw:
        browser=pw.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1600,'height':950},device_scale_factor=1)
            errors=[];requests=[]
            page.on('pageerror',lambda exc:errors.append(str(exc)))
            page.on('request',lambda req:requests.append(req.url))
            page.expose_binding('native_request',lambda source,path,data=None:b.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            from playwright.sync_api import expect
            expect(page.locator('#scene-edit')).to_be_visible(timeout=8000)
            expect(page.locator('#scene-layers .scene-layer')).to_have_count(4)
            page.locator('[data-pick="image/left"]').click()
            expect(page.locator('#scene-field-px')).to_have_value('-300')
            page.locator('#scene-field-px').fill('-210')
            page.locator('#scene-field-px').press('Tab')
            expect(page.locator('#scene-field-px')).to_have_value('-210')
            page.locator('[data-action=doc-save]').click()
            page.wait_for_timeout(500)
            assert json.loads((tmp_path/'out/scene/sample.json').read_text())['assets']['ui']['image']['left']['px']==-210
            assert not errors,errors
            assert not requests,requests
            # Debug capture for non-user-facing review.
            page.screenshot(path=str(tmp_path/'scene_preview.png'))
        finally:
            browser.close()
    b._close()

@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_scene_uv_and_button_state_editor(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    fixture(tmp_path)
    b=NativeBridge(tmp_path)
    from playwright.sync_api import expect
    with playwright.sync_playwright() as pw:
        browser=pw.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1536,'height':900})
            errors=[]
            page.on('pageerror',lambda err:errors.append(str(err)))
            page.expose_binding('native_request',lambda source,path,data=None:b.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.locator('[data-pick="image/left"]').click()
            page.locator('[data-action=scene-source]').click()
            expect(page.locator('#source-preview')).to_have_attribute('src',re.compile(r'^data:image/png;'),timeout=6000)
            page.locator('#source-u0').fill('0.5')
            page.locator('#source-u1').fill('1')
            page.locator('#modal-host [data-action=submit]').click()
            page.locator('[data-pick="button/start"]').click()
            page.locator('[data-action=scene-source]').click()
            page.locator('[data-source-state="on push"]').click()
            expect(page.locator('#source-u0')).to_have_value('0.5')
            page.locator('#source-advanced-uv summary').click()
            page.locator('#source-u0').fill('0')
            page.locator('#source-u1').fill('0.5')
            page.locator('#modal-host [data-action=submit]').click()
            page.locator('[data-action=doc-save]').click()
            page.wait_for_timeout(300)
            doc=json.loads((tmp_path/'out/scene/sample.json').read_text(encoding='utf-8'))
            assert doc['assets']['ui']['image']['left']['uv']['u0']==.5
            assert doc['assets']['ui']['button']['start']['state']['on push']['uv']['u0']==0
            assert not errors,errors
        finally:
            browser.close()
    b._close()


@pytest.mark.integration
def test_scene_rejects_broken_order_and_references_before_replacement(tmp_path):
    import copy
    base=fixture(tmp_path)
    b=NativeBridge(tmp_path)
    target='out/scene/sample.json'
    original=(tmp_path/target).read_bytes()
    opened=b.request('/api/document/open',{'tool':'scene','path':target})
    assert opened['ok']
    invalid=copy.deepcopy(base)
    invalid['asset_order'].append('ui.image.does_not_exist')
    saved=b.request('/api/document/save',{'tool':'scene','path':target,'data':invalid,
                                            'expected_sha256':opened['data']['sha256'],'overwrite':True})
    assert not saved['ok']
    assert (tmp_path/target).read_bytes()==original
    invalid=copy.deepcopy(base)
    invalid['assets']['ui']['button']['start']['state']['idle']['file']='./assets/../escaped.png'
    assert not b.request('/api/document/validate',{'tool':'scene','data':invalid})['data']['valid']
    from server.bridge import validate_scene
    for entry in (17, {'file':'outside.wav'}, {'file':'./assets/.versions/sound.hca'}, {'file':'./assets/.VERSIONS/sound.hca'}, {'file':'./assets/a//b.wav'}, {'file':'./assets/a/./b.wav'}, {'file':'./assets/a/../b.wav'}):
        invalid=copy.deepcopy(base);invalid['assets']['bgm']={'test':entry}
        assert any(i['severity']=='error' and 'bgm.test' in i['message'] for i in validate_scene(invalid))
    valid=copy.deepcopy(base);valid['assets']['bgm']={'first':{'file':'./assets/a file.wav'},'second':{'file':'./assets/b.hca'}}
    assert not [i for i in validate_scene(valid) if i['severity']=='error']
    valid['assets']['ui']['toggle button']['switch']['events']=[{'type':'show','asset':{'group':'button','name':'extra','data':{'se':'missing'}}}]
    assert any('events[0]' in i['message'] and 'SE' in i['message'] for i in validate_scene(valid))
    b._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_scene_source_selector_plist_sprite(tmp_path):
    from playwright.sync_api import expect
    fixture(tmp_path)
    root=Path(__file__).resolve().parents[1]
    for name in ('synthetic.plist','synthetic.png'):
        (tmp_path/'assets'/name).write_bytes((root/'tests/fixtures/motion'/name).read_bytes())
    b=NativeBridge(tmp_path)
    from playwright.sync_api import sync_playwright
    with sync_playwright() as pw:
        browser=pw.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1440,'height':900})
            errors=[]
            page.on('pageerror',lambda err:errors.append(str(err)))
            page.expose_binding('native_request',lambda source,path,data=None:b.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.locator('[data-pick="image/left"]').click()
            page.locator('[data-action=scene-source]').click()
            page.locator('#source-kind').select_option('atlas')
            page.locator('#source-plist').select_option('assets/synthetic.plist')
            expect(page.locator('#source-sprite option')).not_to_have_count(0)
            page.locator('#source-sprite').select_option('synthetic_body.png')
            page.locator('#modal-host [data-action=submit]').click()
            page.locator('[data-action=doc-save]').click()
            page.wait_for_timeout(250)
            saved=json.loads((tmp_path/'out/scene/sample.json').read_text())
            assert saved['assets']['ui']['image']['left']['source']=={
                 'type':'plist_sprite','plist':'./assets/synthetic.plist',
                 'sprite':'synthetic_body.png','texture':'external'}
            # Exercise direct placement from every plist-capable menu, not only
            # replacement of an already placed PNG. No intermediate PNG may be created.
            source={'type':'plist_sprite','plist':'./assets/synthetic.plist',
                    'sprite':'synthetic_body.png','texture':'external'}
            def pick_plist(file_id,prefix):
                expect(page.locator(f'#{file_id} option[value="assets/synthetic.plist"]')).to_have_count(1)
                page.locator(f'[data-browser="{file_id}"] [data-dir-kind]').select_option('atlas')
                assert page.locator(f'#{file_id} option[value="assets/ui.png"]').count()==0
                page.locator(f'#{file_id}').select_option('assets/synthetic.plist')
                expect(page.locator(f'#{prefix}-sprite')).to_be_visible()
                page.locator(f'#{prefix}-sprite-search').fill('synthetic_body')
                page.locator(f'#{prefix}-sprite').select_option('synthetic_body.png')
                expect(page.locator(f'#{prefix}-thumb')).to_have_attribute('src',re.compile('^data:image/png;base64,'))
            for menu,group,name in [('画像をUVで配置','image','atlas_uv'),
                                    ('画像を等角座標で配置','image','atlas_iso'),
                                    ('ボタンをUVで配置','button','atlas_button'),
                                    ('トグルをUVで配置','toggle button','atlas_toggle')]:
                page.locator('#scene-edit').click(button='right',position={'x':30,'y':30})
                page.locator('#scene-context-menu').get_by_role('menuitem',name=menu,exact=True).click()
                page.locator('#new-name').fill(name)
                pick_plist('new-file','new-asset')
                page.locator('#modal-host [data-action=submit]').click()
                expect(page.locator('#modal-host .dialog')).to_have_count(0)
                record=page.evaluate('(args)=>state.doc.data.assets.ui[args[0]][args[1]]',[group,name])
                if group=='image':
                    assert record['source']==source and 'file' not in record and 'uv' not in record
                    if name=='atlas_iso': assert 'isometric' in record
                else:
                    assert all(value=={'source':source} for value in record['state'].values())
            page.locator('#scene-new-group').select_option('image')
            page.locator('[data-action=scene-add]').click()
            page.locator('#new-name').fill('atlas_toolbar')
            pick_plist('new-file','new-asset')
            page.locator('#modal-host [data-action=submit]').click()
            expect(page.locator('#modal-host .dialog')).to_have_count(0)
            page.locator('#scene-edit').click(button='right',position={'x':30,'y':30})
            page.locator('#scene-context-menu').get_by_role('menuitem',name='排他トグルを配置（2個以上）').click()
            page.locator('#exclusive-name').fill('atlas_switch')
            pick_plist('exclusive-file','exclusive-asset')
            page.locator('#modal-host [data-action=submit]').click()
            expect(page.locator('#modal-host .dialog')).to_have_count(0)
            page.locator('[data-pick="toggle button/atlas_toggle"]').click()
            page.locator('[data-action=scene-actions]').click()
            page.locator('#scene-add-type').select_option('show')
            pick_plist('scene-event-file','scene-event-asset')
            page.locator('#scene-action-add').click()
            expect(page.locator('#scene-action-list [data-remove]')).to_have_count(1)
            page.locator('#modal-host [data-action=submit]').click()
            expect(page.locator('#modal-host .dialog')).to_have_count(0)
            page.locator('[data-action=doc-save]').click()
            # Check the persisted data, including event data and both toggle states.
            expect(page.locator('[data-action=doc-save]')).to_be_enabled()
            page.wait_for_timeout(300)
            saved=json.loads((tmp_path/'out/scene/sample.json').read_text())
            ui=saved['assets']['ui']
            assert ui['image']['atlas_toolbar']['source']==source
            assert ui['toggle button']['atlas_toggle']['events'][0]['asset']['data']['source']==source
            for i in (1,2):
                assert ui['toggle button'][f'atlas_switch_{i}']['state']=={'off':{'source':source},'on':{'source':source}}
            assert not any(p.name.casefold() in {'scene_generated','.scene_generated'} for p in (tmp_path/'assets').rglob('*'))
            # The schema intentionally limits background/window to normal images.
            page.locator('[data-action=scene-bg]').click()
            expect(page.locator('#scene-background-file option[value="assets/ui.png"]')).to_have_count(1)
            expect(page.locator('#scene-background-file option[value="assets/synthetic.plist"]')).to_have_count(0)
            page.locator('#modal-host [data-action=cancel]').click()
            page.locator('[data-pick="window/frame"]').click()
            page.locator('[data-action=scene-source]').click()
            expect(page.locator('#source-kind option[value="atlas"]')).to_have_count(0)
            page.locator('#modal-host [data-action=cancel]').click()
            assert not errors,errors
        finally:
            browser.close()
    b._close()

@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_scene_keyboard_save_when_numeric_field_has_focus(tmp_path):
    from playwright.sync_api import sync_playwright, expect
    fixture(tmp_path)
    b=NativeBridge(tmp_path)
    with sync_playwright() as pw:
        browser=pw.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1440,'height':900})
            errors=[]
            page.on('pageerror',lambda err:errors.append(str(err)))
            page.expose_binding('native_request',lambda source,path,data=None:b.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.locator('[data-pick="image/left"]').click()
            page.locator('#scene-field-px').fill('-123')
            page.locator('#scene-field-px').press('Control+s')
            expect(page.locator('#scene-save-status')).to_have_text('保存済み',timeout=8000)
            assert json.loads((tmp_path/'out/scene/sample.json').read_text())['assets']['ui']['image']['left']['px']==-123
            assert not errors,errors
        finally:
            browser.close()
    b._close()


def _legacy_scene_sources(root):
    from support import copy_motion
    from engines.motion.animation import viewer_core
    doc = fixture(root)
    copy_motion(root)
    atlas = viewer_core.load_atlas(root/'assets/synthetic.plist')
    original = viewer_core.extract_sprite(atlas.image, atlas.frames[0])
    locations = ('assets/.scene_generated/body.png', 'scene_generated/body.png', 'assets/scene_generated/body.png')
    for relative in locations:
        path = root/relative
        path.parent.mkdir(parents=True, exist_ok=True)
        original.save(path)
    ui = doc['assets']['ui']
    ui['image']['left'].update(file='./'+locations[0], uv={'u0':0,'v0':0,'u1':1,'v1':1})
    ui['button']['start']['state']['idle']={'file':'./'+locations[1]}
    ui['toggle button']['switch']['events']=[{'type':'show','asset':{'group':'image','name':'event_image','data':{'file':'./'+locations[2],'px':31,'py':-12},'layer':4}}]
    doc['assets']['animation']['anim']={'file':'./assets/synthetic.ExportJson','key':'wait','px':22,'py':15}
    doc['asset_order'].append('animation.anim')
    target = root/'out/scene/sample.json'
    target.write_text(json.dumps(doc, ensure_ascii=False), encoding='utf-8')
    return doc, target, original


@pytest.mark.integration
@pytest.mark.compatibility
def test_generated_scene_sources_migrate_without_raster_dependency(tmp_path):
    from server.scene_source_migration import migrate, generated_references
    from server.asset_dictionary import collect
    from server.paths import files_for, scene_material_folder
    from server.bridge import validate_scene
    doc, target, pixels = _legacy_scene_sources(tmp_path)
    raw = target.read_bytes()
    assert any('生成素材' in i['message'] for i in validate_scene(doc))
    with pytest.raises(ValueError, match='生成素材'):
        scene_image(tmp_path,'image',doc['assets']['ui']['image']['left'])
    report=migrate(tmp_path)
    assert report['ready']==1 and report['blocked']==0, report
    assert target.read_bytes()==raw
    assert not list(target.parent.glob('*.bak'))
    assert len(report['scenes'][0]['references'])==3
    outcome=migrate(tmp_path,expected_plan=report['plan_sha256'])
    assert len(outcome['saved'])==1 and not outcome['failed']
    assert (tmp_path/outcome['saved'][0]['backup']).read_bytes()==raw
    converted=json.loads(target.read_text())
    assert not list(generated_references(converted))
    source={'type':'plist_sprite','plist':'./assets/synthetic.plist','sprite':'synthetic_body.png','texture':'external'}
    ui=converted['assets']['ui']
    assert ui['image']['left']=={**{k:v for k,v in doc['assets']['ui']['image']['left'].items() if k not in ('file','uv')},'source':source}
    assert ui['button']['start']['state']['idle']=={'source':source}
    event=ui['toggle button']['switch']['events'][0]['asset']
    assert event['data']=={'source':source,'px':31,'py':-12} and event['layer']==4
    assert ui['button']['start']['state']['on push']==doc['assets']['ui']['button']['start']['state']['on push']
    assert converted['asset_order']==doc['asset_order'] and converted['critical']==doc['critical']
    assert converted['assets']['animation']==doc['assets']['animation']
    animation_pixels=unpack_image(scene_image(tmp_path,'animation',doc['assets']['animation']['anim'])).tobytes()
    assert all('scene_generated' not in f['path'] for f in files_for(tmp_path,'image'))
    assert all('scene_generated' not in f['path'] for f in scene_material_folder(tmp_path,'assets','image')['directories'])
    dictionaries,_=collect(tmp_path)
    assert 'body.png' not in dictionaries['.png']
    # Delete generated copies only in the fixture, then prove direct rendering is identical.
    for folder in ('assets/.scene_generated','assets/scene_generated','scene_generated'):
        generated=tmp_path/folder/'body.png';assert generated.is_file();generated.unlink()
    assert unpack_image(scene_image(tmp_path,'image',ui['image']['left'])).tobytes()==pixels.tobytes()
    assert unpack_image(scene_image(tmp_path,'button',ui['button']['start'])).tobytes()==pixels.tobytes()
    assert unpack_image(scene_image(tmp_path,'animation',converted['assets']['animation']['anim'])).tobytes()==animation_pixels
    assert migrate(tmp_path)['unchanged']==1


@pytest.mark.integration
@pytest.mark.compatibility
def test_generated_scene_migration_ambiguity_missing_crop_and_conflict(tmp_path):
    from server.scene_source_migration import migrate
    import shutil
    doc,target,_=_legacy_scene_sources(tmp_path)
    # Two exact pixel matches must not be silently resolved using their order.
    shutil.copyfile(tmp_path/'assets/synthetic.plist',tmp_path/'assets/second.plist')
    report=migrate(tmp_path)
    assert report['blocked']==1 and not report['ready'],report
    refs=report['scenes'][0]['references']
    assert len(refs[0]['candidates'])==2
    choices={r['choice_key']:r['candidates'][1] for r in refs}
    resolved=migrate(tmp_path,choices=choices)
    assert resolved['ready']==1
    raw=target.read_bytes()
    target.write_bytes(raw+b'\n')
    with pytest.raises(StorageError,match='変更'):
        migrate(tmp_path,choices=choices,expected_plan=resolved['plan_sha256'])
    assert not list(target.parent.glob('*.bak'))
    doc['assets']['ui']['image']['left']['uv']['u1']=.5
    target.write_text(json.dumps(doc))
    assert migrate(tmp_path,choices=choices)['blocked']==1
    doc['assets']['ui']['image']['left']['uv']['u1']=1
    target.write_text(json.dumps(doc))
    for folder in ('scene_generated','assets/scene_generated'):
        (tmp_path/folder/'body.png').unlink()
    assert migrate(tmp_path,choices=choices)['blocked']==1
    assert not list(target.parent.glob('*.bak'))


def _delete_legacy_pngs_with_original_names(root):
    import hashlib
    from server.scene_source_migration import generated_references
    doc, target, original = _legacy_scene_sources(root)
    # Reproduce the old writer independently, including the dimensions prefix.
    rgba = original.convert('RGBA')
    identifier = hashlib.sha256(f'{rgba.width}x{rgba.height}:'.encode('ascii') + rgba.tobytes()).hexdigest()[:32]
    raw = target.read_text(encoding='utf-8')
    for _, ref in generated_references(doc):
        old = root / ref.removeprefix('./')
        renamed = old.with_name(identifier + '.png')
        old.rename(renamed)
        raw = raw.replace(ref, ref.rsplit('/', 1)[0] + '/' + renamed.name)
        renamed.unlink()
        renamed.parent.rmdir()
    target.write_text(raw, encoding='utf-8')
    return json.loads(raw), target, rgba


@pytest.mark.integration
@pytest.mark.compatibility
def test_generated_scene_sources_recover_deleted_content_addressed_pngs(tmp_path):
    from server.scene_source_migration import migrate, generated_references
    import shutil
    doc, target, rgba = _delete_legacy_pngs_with_original_names(tmp_path)
    raw = target.read_bytes()
    report = migrate(tmp_path)
    assert report['ready'] == 1 and report['blocked'] == 0, report
    assert all(r['match_method'] == 'legacy_filename_sha256' for r in report['scenes'][0]['references'])
    assert target.read_bytes() == raw
    # A duplicate candidate requires an explicit choice, not first-match selection.
    duplicate = tmp_path/'assets/second.plist'
    shutil.copyfile(tmp_path/'assets/synthetic.plist', duplicate)
    ambiguous = migrate(tmp_path)
    assert ambiguous['blocked'] == 1
    assert all(len(r['candidates']) == 2 for r in ambiguous['scenes'][0]['references'])
    with pytest.raises(StorageError, match='変更'):
        migrate(tmp_path, expected_plan=report['plan_sha256'])
    duplicate.unlink()
    # A partial UV or unknown hash must not be rewritten.
    left = doc['assets']['ui']['image']['left']
    left['uv']['u1'] = .5
    target.write_text(json.dumps(doc))
    assert migrate(tmp_path)['blocked'] == 1
    left['uv']['u1'] = 1
    original_file = left['file']
    left['file'] = original_file.rsplit('/', 1)[0] + '/' + '0'*32 + '.png'
    target.write_text(json.dumps(doc))
    assert migrate(tmp_path)['blocked'] == 1
    target.write_bytes(raw)
    texture = tmp_path/'assets/synthetic.png'
    original_texture = texture.read_bytes()
    with Image.open(texture) as source:
        modified = source.convert('RGBA')
    modified.paste((1, 2, 3, 255), (0, 0, *modified.size))
    modified.save(texture)
    with pytest.raises(StorageError, match='変更'):
        migrate(tmp_path, expected_plan=report['plan_sha256'])
    assert migrate(tmp_path)['blocked'] == 1
    texture.write_bytes(original_texture)
    assert target.read_bytes() == raw
    outcome = migrate(tmp_path, expected_plan=report['plan_sha256'])
    assert len(outcome['saved']) == 1 and not outcome['failed']
    assert (tmp_path/outcome['saved'][0]['backup']).read_bytes() == raw
    converted = json.loads(target.read_text())
    assert not list(generated_references(converted))
    ui = converted['assets']['ui']
    assert unpack_image(scene_image(tmp_path, 'image', ui['image']['left'])).tobytes() == rgba.tobytes()
    assert unpack_image(scene_image(tmp_path, 'button', ui['button']['start'])).tobytes() == rgba.tobytes()
    assert not any(tmp_path.rglob('.scene_generated')) and not any(tmp_path.rglob('scene_generated'))


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_generated_scene_migration_preview_apply(tmp_path):
    from support import open_browser
    from playwright.sync_api import expect
    import shutil
    _,target,_=_delete_legacy_pngs_with_original_names(tmp_path)
    shutil.copyfile(tmp_path/'assets/synthetic.plist',tmp_path/'assets/second.plist')
    raw=target.read_bytes()
    native,playwright,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-action=scene-source-migration]').click()
        expect(page.locator('#modal-host')).to_contain_text('要確認 1件',timeout=10000)
        expect(page.locator('#modal-host')).to_contain_text('旧生成PNGなし：ファイル名のSHA-256で照合')
        assert target.read_bytes()==raw
        for select in page.locator('[data-migration-choice]').all():
            select.select_option('1')
        page.locator('[data-action=migration-recheck]').click()
        expect(page.locator('#modal-host')).to_contain_text('変換可能 1件',timeout=10000)
        page.locator('#modal-host [data-action=submit]').click()
        expect(page.locator('#modal-host')).to_contain_text('変換済み 1件',timeout=10000)
        assert target.read_bytes()!=raw
        assert list(target.parent.glob('*.bak'))[0].read_bytes()==raw
        assert not errors,errors
    finally:
        browser.close();playwright.stop();native._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_scene_native_resolution(tmp_path):
    from support import open_browser
    from playwright.sync_api import expect
    doc = fixture(tmp_path)
    doc['assets']['background'] = {}
    source = tmp_path/'out/scene/sample.json'
    source.write_text(json.dumps(doc), encoding='utf-8')
    original = source.read_bytes()
    native, pw, browser, page, errors, requests = open_browser(tmp_path)
    try:
        expect(page.locator('[data-legacy-sidebar], [data-legacy], [data-action=skill-quest-logic]')).to_have_count(0)
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/sample.json"]').click()
        expect(page.locator('#scene-edit')).to_have_attribute('width', '1280')
        expect(page.locator('#scene-edit')).to_have_attribute('height', '720')
        expect(page.locator('#scene-preview')).to_have_attribute('width', '1280')
        expect(page.locator('#scene-preview')).to_have_attribute('height', '720')
        expect(page.locator('#scene-coordinates')).to_contain_text('1280 × 720')
        expect(page.locator('[data-action=scene-resolution-migration]')).to_have_count(0)
        assert source.read_bytes() == original
        assert not errors, errors
        assert not requests, requests
    finally:
        browser.close(); pw.stop(); native._close()

@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_scene_arrow_nudge_keeps_focus_and_groups_repeats(tmp_path):
    from playwright.sync_api import expect
    from support import open_browser
    doc = fixture(tmp_path)
    native, pw, browser, page, errors, requests = open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/sample.json"]').click()
        row = page.locator('[data-pick="image/left"]')
        row.click()
        expect(row).to_be_focused()
        field = page.locator('#scene-field-px')
        old_row, old_field = row.element_handle(), field.element_handle()
        # Real repeated keydown events (Playwright sets repeat after first down).
        for _ in range(75):
            page.keyboard.down('ArrowRight')
        page.keyboard.up('ArrowRight')
        expect(field).to_have_value('-225')
        expect(row).to_be_focused()
        assert old_row.evaluate('(el)=>el.isConnected')
        assert old_field.evaluate('(el)=>el.isConnected')
        assert page.evaluate('state.history.length') == 1
        page.keyboard.press('Shift+ArrowUp')
        expect(page.locator('#scene-field-py')).to_have_value('30')
        assert page.evaluate('state.history.length') == 2
        page.keyboard.press('Control+z')
        expect(row).to_be_focused()
        expect(page.locator('#scene-field-py')).to_have_value('20')
        page.keyboard.press('Control+z')
        expect(field).to_have_value('-300')
        page.keyboard.press('Control+y')
        expect(field).to_have_value('-225')
        # Selection of multiple objects changes both by exactly the same delta.
        page.locator('[data-pick="button/start"]').click(modifiers=['Control'])
        page.keyboard.press('ArrowLeft')
        assert page.evaluate('[state.doc.data.assets.ui.image.left.px,state.doc.data.assets.ui.button.start.px]') == [-226,299]
        # A field step edits just the selected object's coordinate and keeps focus.
        page.locator('#scene-field-px').focus()
        for _ in range(3):
            page.keyboard.down('ArrowUp')
        page.keyboard.up('ArrowUp')
        expect(page.locator('#scene-field-px')).to_have_value('302')
        expect(page.locator('#scene-field-px')).to_be_focused()
        assert page.evaluate('state.doc.data.assets.ui.image.left.px') == -226
        # Preview, modal, and search controls cannot move the selected object.
        before = page.evaluate('JSON.stringify(state.doc.data)')
        for selector in ['#scene-preview', '#scene-search', '#scene-snap-size']:
            page.locator(selector).focus()
            page.keyboard.press('ArrowRight')
            assert page.evaluate('JSON.stringify(state.doc.data)') == before
        page.locator('#scene-diagnostic').click()
        page.keyboard.press('ArrowRight')
        page.keyboard.press('Escape')
        assert page.evaluate('JSON.stringify(state.doc.data)') == before
        # A held key cannot start moving a newly selected object.
        page.locator('[data-pick="image/left"]').click()
        page.keyboard.down('ArrowRight')
        page.locator('[data-pick="button/start"]').click()
        held_before = page.evaluate('JSON.stringify(state.doc.data)')
        page.keyboard.down('ArrowRight')
        page.keyboard.up('ArrowRight')
        assert page.evaluate('JSON.stringify(state.doc.data)') == held_before
        before = held_before
        # Clicking blank space really deselects rather than selecting row one.
        page.locator('#scene-edit').click(position={'x':4,'y':4})
        assert page.evaluate('SceneStudio.selection()') == []
        page.keyboard.press('ArrowRight')
        assert page.evaluate('JSON.stringify(state.doc.data)') == before
        assert not errors, errors
        assert not requests, requests
    finally:
        browser.close(); pw.stop(); native._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_scene_arrows_move_snapped_isometric_and_protect_hidden_selection(tmp_path):
    from playwright.sync_api import expect
    from support import open_browser
    doc = fixture(tmp_path)
    item = doc['assets']['ui']['image']['left']
    item.update(px=0, py=0, isometric={'x':0,'y':0,'z':0,'tile_width':128,'tile_height':64,'snap':True})
    (tmp_path/'out/scene/sample.json').write_text(json.dumps(doc),encoding='utf-8')
    native, pw, browser, page, errors, requests = open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/sample.json"]').click()
        page.locator('[data-pick="image/left"]').click()
        page.keyboard.press('ArrowRight')
        expect(page.locator('#scene-field-px')).to_have_value('128')
        expect(page.locator('#scene-iso-x')).to_have_value('1')
        expect(page.locator('#scene-iso-y')).to_have_value('-1')
        page.keyboard.press('ArrowUp')
        expect(page.locator('#scene-field-py')).to_have_value('64')
        expect(page.locator('#scene-iso-x')).to_have_value('0')
        expect(page.locator('#scene-iso-y')).to_have_value('-2')
        page.locator('[data-eye="image/left"]').click()
        page.locator('[data-pick="image/left"]').focus()
        history = page.evaluate('state.history.length')
        page.keyboard.press('ArrowRight')
        assert page.evaluate('state.doc.data.assets.ui.image.left.px') == 128
        assert page.evaluate('state.history.length') == history
        assert not errors, errors
    finally:
        browser.close(); pw.stop(); native._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_scene_layer_rename_bulk_delete_and_text_copy(tmp_path):
    """Real UI controls retain references, preserve multi-selection and copy text."""
    from playwright.sync_api import expect
    from server.scene_features import validate_interactions
    from support import open_browser
    doc = fixture(tmp_path)
    ui = doc['assets']['ui']
    # An event-owned child is also a scroll member; a surviving nested toggle
    # has a hide reference to the root image that will be renamed/deleted.
    child = {'group': 'image', 'name': 'child', 'layer': 1,
             'data': dict(ui['image']['left']), 'critical': False, 'prefetch': False}
    ui['toggle button']['switch']['events'] = [{'type': 'show', 'asset': child},
                                              {'type': 'hide', 'target': 'ui.image.left'}]
    doc['scroll_groups'] = {'list': {'px': 0, 'py': 0, 'width': 640, 'height': 480,
                                     'scroll_x': False, 'scroll_y': True,
                                     'members': ['ui.image.child', 'ui.image.left']}}
    doc['prefetch'] = ['ui.image.left']
    path = tmp_path / 'out/scene/sample.json'
    path.write_text(json.dumps(doc, ensure_ascii=False), encoding='utf8')
    native, pw, browser, page, errors, requests = open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/sample.json"]').click()
        # Full selection includes collapsed groups, then can be cleared.
        page.locator('#scene-select-listed').click()
        assert len(page.evaluate('SceneStudio.selection()')) == 4
        expect(page.locator('#scene-selection-count')).to_contain_text('一覧外 1件')
        page.locator('#scene-clear-selection').click()
        page.locator('[data-scroll-expand="list"]').click()
        row = page.locator('[data-pick="image/left"]')
        stable_row = row.element_handle()
        row.dblclick()
        expect(page.locator('#modal-value')).to_have_value('left')
        page.locator('#modal-host [data-action=cancel]').click()
        assert stable_row.evaluate('(el)=>el.isConnected')
        row.click()
        page.keyboard.press('F2')
        expect(page.locator('#modal-value')).to_have_value('left')
        page.locator('#modal-value').fill('child')
        page.locator('#modal-host [data-action=submit]').click()
        expect(page.locator('.dialog-error')).to_contain_text('同名')
        assert page.evaluate('state.doc.data') == doc
        page.locator('#modal-value').fill('renamed')
        page.locator('#modal-value').press('Enter')
        renamed = page.locator('[data-pick="image/renamed"]')
        expect(renamed).to_be_visible()
        saved = page.evaluate('state.doc.data')
        assert saved['assets']['ui']['image']['renamed'] == ui['image']['left']
        assert saved['asset_order'][0] == 'ui.image.renamed'
        assert saved['critical'] == saved['prefetch'] == ['ui.image.renamed']
        assert saved['scroll_groups']['list']['members'] == ['ui.image.child', 'ui.image.renamed']
        assert saved['assets']['ui']['toggle button']['switch']['events'][1]['target'] == 'ui.image.renamed'
        assert not validate_interactions(saved)
        assert page.evaluate('state.history.length') == 1
        page.keyboard.press('Control+z')
        expect(row).to_be_visible()
        assert page.evaluate('state.doc.data') == doc
        page.keyboard.press('Control+y')
        expect(renamed).to_be_visible()
        renamed.click()
        # Confirm that selected displayed text does not trigger object copy.
        page.locator('.scene-inspector-header strong').evaluate('''node=>{
            const range=document.createRange();range.selectNodeContents(node);
            getSelection().removeAllRanges();getSelection().addRange(range);
        }''')
        result = page.evaluate('''()=>{const event=new KeyboardEvent('keydown',{key:'c',ctrlKey:true,bubbles:true,cancelable:true});document.querySelector('#scene-edit').dispatchEvent(event);return {prevented:event.defaultPrevented,text:getSelection().toString()};}''')
        assert result == {'prevented': False, 'text': 'renamed'}
        page.evaluate('getSelection().removeAllRanges()')
        # Spy on the actual clipboard fallback to verify text, not an asset JSON.
        page.evaluate('''()=>{Object.defineProperty(navigator,'clipboard',{value:undefined,configurable:true});
            document.execCommand=(cmd)=>{window.copiedText=document.activeElement.value;return cmd==='copy';};}''')
        page.locator('#scene-copy-names').click()
        assert page.evaluate('window.copiedText') == 'renamed'
        page.locator('[data-action=scene-copy-source]').click()
        assert './assets/ui.png' in page.evaluate('window.copiedText')
        page.evaluate('document.execCommand=()=>false')
        page.locator('[data-action=scene-copy-ref]').click()
        expect(page.locator('#scene-copy-text')).to_have_value('ui.image.renamed')
        assert page.locator('#scene-copy-text').evaluate('(el)=>el.selectionEnd-el.selectionStart') == len('ui.image.renamed')
        page.locator('#modal-host [data-action=submit]').click()
        # Select via checkboxes, then right-click an already selected row.
        page.locator('[data-select-layer="toggle button/switch"]').click()
        assert set(page.evaluate('SceneStudio.selection()')) == {'image/renamed', 'toggle button/switch'}
        expect(page.locator('#scene-selection-count')).to_contain_text('2件選択')
        renamed.click(button='right')
        expect(page.locator('#scene-context-menu')).to_contain_text('2件を削除')
        page.locator('#scene-context-menu').get_by_role('menuitem',name='2件を削除').click()
        expect(page.locator('.scene-delete-targets')).to_have_value('ui.image.renamed\nui.toggle button.switch')
        expect(page.locator('#modal-host')).to_contain_text('追加表示要素 1件')
        page.locator('#modal-host [data-action=cancel]').click()
        assert page.evaluate('state.doc.data') == saved
        assert len(page.evaluate('SceneStudio.selection()')) == 2
        page.locator('#scene-bulk-delete').click()
        page.locator('#modal-host [data-action=submit]').click()
        expect(renamed).to_have_count(0)
        deleted = page.evaluate('state.doc.data')
        assert deleted['scroll_groups']['list']['members'] == []
        assert deleted['critical'] == deleted['prefetch'] == []
        assert deleted['asset_order'] == ['ui.button.start', 'ui.window.frame']
        assert not validate_interactions(deleted)
        assert page.evaluate('state.history.length') == 2
        page.keyboard.press('Control+z')
        assert page.evaluate('state.doc.data') == saved
        # Shift range follows actual row order, not the underlying group order.
        rows = page.locator('#scene-layers [data-pick]')
        keys = rows.evaluate_all('(rows)=>rows.map(row=>row.dataset.pick)')
        rows.first.click()
        rows.last.click(modifiers=['Shift'])
        assert set(page.evaluate('SceneStudio.selection()')) == set(keys)
        # Filtering does not silently expand the explicit select-listed action.
        page.locator('#scene-search').fill('renamed')
        expect(page.locator('#scene-selection-count')).to_contain_text('一覧外')
        page.locator('#scene-select-listed').click()
        assert page.evaluate('SceneStudio.selection()') == ['image/renamed']
        page.locator('#scene-clear-selection').click()
        assert page.evaluate('SceneStudio.selection()') == []
        expect(page.locator('#scene-bulk-delete')).to_be_disabled()
        # Save and verify the backend's complete validation/reopen path.
        page.locator('[data-action=doc-save]').click()
        expect(page.locator('#scene-save-status')).to_have_text('保存済み')
        assert json.loads(path.read_text(encoding='utf8')) == saved
        reopened = native.request('/api/document/open', {'tool': 'scene', 'path': 'out/scene/sample.json'})
        assert reopened['ok'] and reopened['data']['data'] == saved
        assert not errors, errors
        assert not requests, requests
    finally:
        browser.close(); pw.stop(); native._close()

@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_scene_window_resize_keeps_native_frame_and_editable_guides(tmp_path):
    from playwright.sync_api import sync_playwright, expect
    doc=fixture(tmp_path)
    record=doc['assets']['ui']['window']['frame']
    record.update(px=0,py=0,sx=1,sy=1,fill='repeat')
    doc['assets']['background']={}
    (tmp_path/'out/scene/sample.json').write_text(json.dumps(doc))
    bridge=NativeBridge(tmp_path)
    with sync_playwright() as pw:
        browser=pw.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1600,'height':950})
            errors=[]
            page.on('pageerror',lambda exc:errors.append(str(exc)))
            page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.locator('[data-pick="window/frame"]').click()
            # Window at scene centre, 220x100 with 7px opaque blue borders.
            pixel='([x,y])=>Array.from(document.querySelector("#scene-preview").getContext("2d").getImageData(x,y,1,1).data)'
            page.wait_for_function('()=>document.querySelector("#scene-preview").getContext("2d").getImageData(530,310,1,1).data[2]===220')
            page.locator('#scene-field-sx').fill('2');page.locator('#scene-field-sx').press('Tab')
            page.locator('#scene-field-sy').fill('2');page.locator('#scene-field-sy').press('Tab')
            page.wait_for_function('()=>document.querySelector("#scene-preview").getContext("2d").getImageData(420,260,1,1).data[2]===220')
            assert page.evaluate(pixel,[426,267])==[30,30,220,255]
            assert page.evaluate(pixel,[427,267])[0]>100  # inside after exactly seven pixels, not fourteen
            expect(page.locator('#scene-window-display-size')).to_contain_text('440 × 200')
            page.locator('[data-action=scene-window-edit]').click()
            expect(page.locator('#nine-source')).to_be_visible()
            expect(page.locator('#nine-result-size')).to_contain_text('440 × 200')
            # Drag the left guide from 7 to 5 pixels.
            box=page.locator('#nine-source').bounding_box()
            page.mouse.move(box['x']+box['width']*7/24,box['y']+box['height']/2)
            page.mouse.down();page.mouse.move(box['x']+box['width']*5/24,box['y']+box['height']/2);page.mouse.up()
            expect(page.locator('#nine-left')).to_have_value('5')
            page.locator('#nine-width').fill('240')
            expect(page.locator('#nine-result-size')).to_contain_text('480 × 200')
            page.locator('#nine-right').fill('30')
            expect(page.locator('#modal-host [data-action=submit]')).to_be_disabled()
            page.locator('#nine-right').fill('7')
            expect(page.locator('#modal-host [data-action=submit]')).to_be_enabled()
            page.locator('#modal-host [data-action=submit]').click()
            expect(page.locator('#modal-host .dialog')).to_have_count(0)
            page.locator('[data-action=doc-save]').click()
            page.wait_for_function('()=>!state.dirty')
            saved=json.loads((tmp_path/'out/scene/sample.json').read_text())['assets']['ui']['window']['frame']
            assert saved['size']['width']==240 and saved['slice']['left']==5 and saved['sx']==2
            assert not errors,errors
        finally:
            browser.close();bridge._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromium is unavailable')
def test_scene_window_stretch_samples_between_source_pixels(tmp_path):
    from support import open_browser

    doc = fixture(tmp_path)
    doc['assets']['background'] = {}
    record = doc['assets']['ui']['window']['frame']
    doc['assets']['ui'] = {'window': {'frame': record}}
    doc['asset_order'] = ['ui.window.frame']
    doc['critical'] = []
    record.update(px=0, py=0, sx=1, sy=1, fill='stretch', slice_mode='horizontal',
                  size={'width': 12, 'height': 8},
                  slice={'left': 1, 'right': 1, 'top': 0, 'bottom': 0})
    source = Image.new('RGBA', (4, 1))
    source.putdata([(255, 0, 0, 255), (0, 255, 0, 255),
                    (255, 255, 0, 255), (0, 0, 255, 255)])
    source.save(tmp_path/'assets/window.png')
    (tmp_path/'out/scene/sample.json').write_text(json.dumps(doc), encoding='utf-8')
    native, playwright, browser, page, errors, _ = open_browser(tmp_path)
    pixel = '''([x, y]) => Array.from(document.querySelector('#scene-preview')
        .getContext('2d').getImageData(x, y, 1, 1).data)'''
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/sample.json"]').click()
        page.wait_for_function(f'() => ({pixel})([634, 360])[0] === 255')
        assert page.evaluate(pixel, [645, 360]) == [0, 0, 255, 255]
        red, green, blue, alpha = page.evaluate(pixel, [639, 360])
        assert 0 < red < 255
        assert (green, blue, alpha) == (255, 0, 255)
        assert not errors, errors
    finally:
        browser.close()
        playwright.stop()
        native._close()


@pytest.mark.integration
def test_scene_window_three_slice_modes_repeat_and_stretch(tmp_path):
    fixture(tmp_path)
    source=Image.new('RGBA',(5,5))
    column_colors=[(255,0,0,255),(0,255,0,255),(255,255,0,255),(0,255,255,255),(0,0,255,255)]
    row_colors=[(255,0,0,255),(0,255,0,255),(255,255,0,255),(0,255,255,255),(0,0,255,255)]
    for y in range(5):
        for x in range(5):
            source.putpixel((x,y), column_colors[x] if y < 5 else row_colors[y])
    source.save(tmp_path/'assets'/'window3.png')

    horizontal={'file':'./assets/window3.png','size':{'width':11,'height':8},'slice':{'left':1,'right':1,'top':0,'bottom':0},'fill':'repeat','slice_mode':'horizontal'}
    raster=unpack_image(scene_image(tmp_path,'window',horizontal))
    assert raster.size==(11,8)
    assert raster.getpixel((0,4))==column_colors[0]
    assert raster.getpixel((10,4))==column_colors[4]
    assert [raster.getpixel((x,4)) for x in range(1,10)]==[column_colors[(i%3)+1] for i in range(9)]

    horizontal['fill']='stretch'
    stretch=unpack_image(scene_image(tmp_path,'window',horizontal))
    assert stretch.getpixel((0,4))==column_colors[0]
    assert stretch.getpixel((10,4))==column_colors[4]
    assert stretch.getpixel((3,4)) == (85,255,0,255)

    vertical_source=Image.new('RGBA',(5,5))
    for y in range(5):
        for x in range(5):
            vertical_source.putpixel((x,y), row_colors[y])
    vertical_source.save(tmp_path/'assets'/'window3v.png')
    vertical={'file':'./assets/window3v.png','size':{'width':8,'height':11},'slice':{'left':0,'right':0,'top':1,'bottom':1},'fill':'repeat','slice_mode':'vertical'}
    raster=unpack_image(scene_image(tmp_path,'window',vertical))
    assert raster.size==(8,11)
    assert raster.getpixel((4,0))==row_colors[0]
    assert raster.getpixel((4,10))==row_colors[4]
    assert [raster.getpixel((4,y)) for y in range(1,10)]==[row_colors[(i%3)+1] for i in range(9)]
