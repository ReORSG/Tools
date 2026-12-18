"""Regression tests for the reported integrated-tool differences.

The supplied character.md defines a fixed 33-stage speed-level mapping.
The speed enum must work without external Markdown files at runtime.
"""
from __future__ import annotations

import pytest

from browser_support import chromium_path

import json
from pathlib import Path

from engines.quest.quest_core import validate_quest
from server.native_bridge import NativeBridge
from server.quest_assets import enemy_assets, speed_codes
from server.quest_item_master import item_master_files, load_item_master


def result(bridge: NativeBridge, operation: str, data: dict | None = None):
    reply = bridge.request(operation, data)
    assert reply['ok'], reply
    return reply['data']


@pytest.mark.integration
@pytest.mark.compatibility
def test_scene_v1_auto_upgrade_preserves_existing_and_backs_up(tmp_path: Path):
    bridge = NativeBridge(tmp_path)
    target = tmp_path/'out/scene/intro.json'
    target.parent.mkdir(parents=True, exist_ok=True)
    v1 = {'version': 1, 'scene': 'intro',
          'assets': {'ui': {'image': {}, 'button': {}}}}
    original = (json.dumps(v1, ensure_ascii=False) + '\n').encode('utf-8')
    target.write_bytes(original)
    try:
        opened = result(bridge, '/api/document/open',
                        {'tool': 'scene', 'path': 'out/scene/intro.json'})
        assert opened['migrated_from'] == 1
        assert opened['data']['version'] == 2
        assert opened['data']['assets']['ui']['toggle button'] == {}
        assert opened['data']['asset_order'] == []
        assert json.loads(target.read_text(encoding='utf-8')) == opened['data']
        backups = list(target.parent.glob('intro.json.*.bak'))
        assert len(backups) == 1
        assert backups[0].read_bytes() == original
        # A subsequent open does not repeatedly change the file or add backups.
        second = result(bridge, '/api/document/open',
                        {'tool': 'scene', 'path': 'out/scene/intro.json'})
        assert second['migrated_from'] is None
        assert len(list(target.parent.glob('intro.json.*.bak'))) == 1
    finally:
        bridge._close()


@pytest.mark.integration
def test_directory_enemies_are_ids_and_not_master_records(tmp_path: Path):
    folder = tmp_path/'assets/image/character/sprite'
    folder.mkdir(parents=True)
    for name in ('mini_12_l.ExportJson', 'mini_9001_l.ExportJson',
                 'mini_0009_l.ExportJson', 'else.json'):
        (folder/name).write_text('{}', encoding='utf-8')
    result_data = enemy_assets(tmp_path)
    assert [item['id'] for item in result_data['entries']] == [12, 9001]
    assert result_data['entries'][0]['path'].endswith('mini_12_l.ExportJson')


@pytest.mark.integration
def test_item_master_uses_only_offline_namespace(tmp_path: Path):
    legacy = tmp_path/'assets/data/item/equipment.csv'
    legacy.parent.mkdir(parents=True)
    legacy.write_text('ID,Name,Description,Category\n12,刀,基本武器,weapon\n', encoding='utf-8-sig')
    assert item_master_files(tmp_path)['files'] == []
    with pytest.raises(ValueError):
        load_item_master(tmp_path, 'assets/data/item/equipment.csv')
    relative = 'out/data/item/offline_item_master.csv'
    path = tmp_path/relative
    path.parent.mkdir(parents=True)
    path.write_text('ID,Name,IconFileName\n12,刀,weapon.png\n',encoding='utf-8-sig')
    assert load_item_master(tmp_path)['items'] == {'12':'刀'}
    bridge = NativeBridge(tmp_path)
    try:
        files = result(bridge, '/api/quest/item-master-files')['files']
        assert [x['path'] for x in files] == [relative]
        assert not bridge.request('/api/quest/item-master?path=assets%2Fdata%2Fitem%2Fequipment.csv')['ok']
        assert result(bridge, '/api/quest/item-master')['items'] == {'12':'刀'}
    finally:
        bridge._close()


@pytest.mark.integration
def test_character_speed_level_mapping_matches_supplied_spec(tmp_path: Path):
    from engines.quest.speed import SPEED_LABELS, SPEED_TO_LEVEL, MAX_SPEED_LEVEL

    codes = speed_codes(tmp_path)  # No external character.md is needed.
    assert codes['found'] and codes['path'] == 'built-in:character.md'
    # Independent oracle from the supplied character.md, not a value derived
    # from the same implementation constants as the API under test.
    expected_labels = [f'SS{n}' for n in range(9, 0, -1)] + [
        f'{rank}{suffix}' for rank in ('SS', 'S', 'A', 'B', 'C', 'D', 'E', 'F')
        for suffix in ('+', '', '-')
    ]
    assert len(expected_labels) == 33
    assert codes['entries'] == [
        {'label': label, 'value': level} for level, label in enumerate(expected_labels)
    ]
    assert tuple(expected_labels) == SPEED_LABELS
    assert all(SPEED_TO_LEVEL[label] == level for level, label in enumerate(expected_labels))
    assert MAX_SPEED_LEVEL == 32
    assert SPEED_TO_LEVEL['SS9'] == 0
    assert SPEED_TO_LEVEL['SS1'] == 8
    assert SPEED_TO_LEVEL['SS+'] == 9
    assert SPEED_TO_LEVEL['SS'] == 10
    assert SPEED_TO_LEVEL['SS-'] == 11
    assert SPEED_TO_LEVEL['S+'] == 12
    assert SPEED_TO_LEVEL['S'] == 13
    assert SPEED_TO_LEVEL['S-'] == 14
    assert SPEED_TO_LEVEL['A+'] == 15
    assert SPEED_TO_LEVEL['F-'] == 32
    assert SPEED_TO_LEVEL['F+'] == 30
    assert codes['entries'] == speed_codes(tmp_path)['entries']


@pytest.mark.integration
def test_attribute_codes_are_stored_as_integers(tmp_path: Path):
    from engines.quest import quest_core
    doc = quest_core.empty_quest()
    doc['enemy_status']['9'] = {'objecttype':0,'animationeffect':0,'attribute': 0, 'hp': 1, 'attack': 1,
                                'defense': 1, 'speed': 9, 'skill1': 1,
                                'skill2': 2, 'gold': 0}
    doc['wave1']['placement']['slots']['1'] = {'bosstype':0,'id': 9, 'multi': [], 'drop': {}}
    assert not [f for f in validate_quest(doc) if f.severity == 'error']
    encoded = quest_core.serialize_quest(doc)
    assert json.loads(encoded)['enemy_status']['9']['attribute'] == 0
    doc['enemy_status']['9']['attribute'] = '斬'
    assert any(f.code == 'QUEST_ATTRIBUTE_VALUE' for f in validate_quest(doc))


@pytest.mark.browser
def test_quest_gui_uses_attribute_and_speed_dropdowns(tmp_path: Path):
    import shutil
    import pytest
    if not chromium_path():
        pytest.skip('Chromium is not installed')
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    from server.native_html import build_html

    folder = tmp_path/'assets/image/character/sprite'
    folder.mkdir(parents=True)
    (folder/'mini_9_l.ExportJson').write_text('{}', encoding='utf-8')
    quest = {'clear_rewards': [], 'enemy_status': {
        '9': {'objecttype':0,'animationeffect':0,'attribute': 0, 'hp': 100, 'attack': 10, 'defense': 5,
              'speed': 0, 'skill1': 1, 'skill2': 2, 'gold': 0}},
        'wave1': {'placement': {'mode': 'fixed', 'slots': {
            '1': {'bosstype':0,'id': 9, 'multi': [], 'drop': {}}}}}}
    target = tmp_path/'out/quest/1.json'
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(quest, ensure_ascii=False), encoding='utf-8')
    service = NativeBridge(tmp_path)
    with playwright.sync_playwright() as p:
        browser = p.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width': 1440, 'height': 900})
            failures = []
            page.on('pageerror', lambda error: failures.append(str(error)))
            page.expose_binding('native_request', lambda source, path, data=None: service.request(path, data))
            page.evaluate('window.pywebview={api:{request:(path,data)=>window.native_request(path,data)}}')
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.locator('[data-route=quest]').click()
            page.locator('[data-file="out/quest/1.json"]').click()
            page.locator('#quest-grid [data-quest-slot="1"]').click()
            attr = page.locator('[data-inline-status="attribute"]')
            speed = page.locator('[data-inline-status="speed"]')
            expect(attr.locator('option')).to_have_count(5)
            expect(speed.locator('option')).to_have_count(34)
            expect(speed.locator('option[value="0"]')).to_have_text('SS9')
            expect(speed.locator('option[value="32"]')).to_have_text('F-')
            attr.select_option('3')
            speed.select_option('32')
            page.locator('[data-action="doc-save"]').click()
            expect(page.locator('[data-action="doc-save"]')).to_be_disabled()
            saved = json.loads(target.read_text(encoding='utf-8'))
            assert saved['enemy_status']['9']['attribute'] == 3
            assert saved['enemy_status']['9']['speed'] == 32
            assert not failures, failures
        finally:
            browser.close()
            service._close()


@pytest.mark.browser
def test_atlas_playback_displays_frames_even_when_renderer_is_slower_than_60fps(tmp_path: Path):
    """A slow frame API must not discard every rendered image during playback."""
    import shutil
    import pytest
    if not chromium_path():
        pytest.skip('Chromium is not installed')
    pw = pytest.importorskip('playwright.sync_api')
    from server.native_html import build_html
    from PIL import Image
    from io import BytesIO
    import base64

    out = BytesIO()
    Image.new('RGBA', (1, 1), (24, 68, 140, 255)).save(out, format='PNG')
    image_uri = 'data:image/png;base64,' + base64.b64encode(out.getvalue()).decode('ascii')
    with pw.sync_playwright() as p:
        browser = p.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
        try:
            page = browser.new_page()
            errors = []
            page.on('pageerror', lambda err: errors.append(str(err)))
            page.evaluate('''imageUri => {
                window.fakeFrames=[];window.exported=[];
                window.pywebview={api:{request:async (path,data)=>{
                    const url=new URL(path,'https://local.invalid');
                    if(url.pathname==='/api/ui/preferences')return {ok:true,data:{last_tool:'home'}};
                    if(url.pathname==='/api/viewer/frame'){
                        await new Promise(done=>setTimeout(done,35));
                        window.fakeFrames.push(Number(url.searchParams.get('frame')));
                        return {ok:true,data:imageUri};
                    }
                    if(url.pathname==='/api/viewer/export'){window.exported.push(data);return {ok:true,data:{path:'out/viewer/frame.png',width:1,height:1}};}
                    if(url.pathname==='/api/viewer/details')return {ok:true,data:{sprites:[],bones:[],missing_images:[],particle_emitters:[],alignment:''}};
                    return {ok:true,data:{}};
                }}};
            }''', image_uri)
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.evaluate('''() => {
                state.route='atlas';
                state.atlas={kind:'motion',path:'assets/fake.ExportJson',
                             armatures:{rig:{walk:{duration:24}}},warnings:[]};
                document.getElementById('view').innerHTML='<div id="editor"></div>';
                AtlasStudio.render();
                window.imgUpdates=0;
                new MutationObserver(events=>{
                    for(const e of events)if(e.attributeName==='src')window.imgUpdates++;
                }).observe(document.getElementById('atlas-motion-image'),{attributes:true});
            }''')
            page.locator('#atlas-motion-play').click()
            page.wait_for_timeout(450)
            updates = page.evaluate('({frames:window.fakeFrames,images:window.imgUpdates})')
            assert len(set(updates['frames'])) >= 3, updates
            assert updates['images'] >= 3, updates
            # Capture the displayed image at the exact moment the save is clicked.
            page.evaluate('''() => {const b=document.querySelector('#atlas-motion-export');
              window.clickedFrame=Number(document.querySelector('#atlas-displayed-frame').textContent.match(/([0-9]+)f/)[1]);b.click();}''')
            page.wait_for_function('exported.length===1')
            assert page.evaluate('exported[0].frame') == page.evaluate('clickedFrame')
            page.locator('#atlas-motion-slider').fill('5')
            from playwright.sync_api import expect
            expect(page.locator("#atlas-displayed-frame")).to_have_text("表示フレーム：5f")
            assert page.locator('#atlas-motion-play').inner_text() == '再生'
            assert not errors, errors
        finally:
            browser.close()


@pytest.mark.browser
def test_scene_scale_xy_wheel_steps_by_one_tenth(tmp_path: Path):
    import shutil
    import pytest
    if not chromium_path():
        pytest.skip('Chromium is not installed')
    pw = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    from server.native_html import build_html

    scene = {'version': 2, 'scene': 'test',
             'assets': {'ui': {'image': {
                 'sample': {'file': './assets/missing.png', 'px': 0, 'py': 0,
                            'sx': 1, 'sy': 1, 'rotate': 0}},
                'button': {}, 'toggle button': {}, 'window': {}},
                'background': {}, 'animation': {}, 'se': {}, 'bgm': {}},
             'asset_order': ['ui.image.sample'], 'critical': [], 'prefetch': []}
    target = tmp_path/'out/scene/test.json'
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(scene, ensure_ascii=False), encoding='utf-8')
    service = NativeBridge(tmp_path)
    with pw.sync_playwright() as p:
        browser = p.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width': 1440, 'height': 900})
            page.expose_binding('native_request', lambda source, path, data=None: service.request(path, data))
            page.evaluate('window.pywebview={api:{request:(path,data)=>window.native_request(path,data)}}')
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/test.json"]').click()
            page.locator('[data-pick="image/sample"]').click()
            for axis in ('sx', 'sy'):
                control = page.locator('#scene-field-' + axis)
                expect(control).to_have_value('1')
                control.hover()
                page.mouse.wheel(0, -160)
                expect(control).to_have_value('1.1')
                page.mouse.wheel(0, 95)
                expect(control).to_have_value('1')
            assert page.evaluate("state.doc.data.assets.ui.image.sample.sx") == 1
            assert page.evaluate("state.doc.data.assets.ui.image.sample.sy") == 1
        finally:
            browser.close()
            service._close()
