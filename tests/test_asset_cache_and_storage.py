"""Additional integration checks discovered by the 2026-11-28 source audit."""
from __future__ import annotations

from browser_support import chromium_path

import base64
import gzip
import io
import json
import plistlib
import shutil
import time
from pathlib import Path

import pytest
from PIL import Image

from server import bridge
from server import scene_logic
from server.native_bridge import NativeBridge
from server.scene_animation_batch import animation_sheet
from server.scene_render import animation_source_signature, scene_image
from engines.motion.animation.viewer_core import decode_particle_embedded_image


SOURCE = Path(__file__).parent / 'fixtures' / 'motion'


@pytest.mark.integration
def test_motion_exportjson_lists_particle_display_dependencies():
    source = {'config_file_path': ['shared.plist'], 'armature_data': [
        {'bone_data': [{'display_data': [
            {'displayType': 2, 'plist': 'shared.plist'},
            {'displayType': 2, 'plist': 'emitters/particle.plist', 'name': 'unused.plist'},
        ]}]},
    ]}
    assert scene_logic.call('read-motion-exportjson', source)['references'] == [
        'shared.plist', 'emitters/particle.plist',
    ]


@pytest.mark.unit
def test_particle_embedded_png_decodes_raw_and_wrapped_bytes():
    buffer = io.BytesIO()
    with Image.new('RGBA', (2, 1), (20, 40, 80, 128)) as original:
        original.save(buffer, format='PNG')
    png = buffer.getvalue()
    split = len(png) // 2
    concatenated = gzip.compress(png[:split]) + gzip.compress(png[split:])
    for payload in (png, gzip.compress(png), base64.b64encode(png).decode('ascii'), concatenated):
        with decode_particle_embedded_image(payload) as decoded:
            assert decoded.size == (2, 1)
            assert decoded.getpixel((1, 0)) == (20, 40, 80, 128)
    with pytest.raises(ValueError, match='gzip'):
        decode_particle_embedded_image(gzip.compress(png) + gzip.compress(b'broken')[:-4])


def add_fixture(root: Path) -> dict:
    assets = root / 'assets'
    assets.mkdir(parents=True, exist_ok=True)
    for name in ('synthetic.ExportJson', 'synthetic.plist', 'synthetic.png'):
        shutil.copyfile(SOURCE / name, assets / name)
    return {'file': './assets/synthetic.ExportJson', 'key': 'attack'}


def complete_sheet(root: Path, entry: dict) -> dict:
    deadline = time.monotonic() + 20
    while time.monotonic() < deadline:
        result = animation_sheet(root, entry, 0, 2)
        if not result.get('pending'):
            return result
        time.sleep(.05)
    pytest.fail('Animation sheet did not finish in time')


@pytest.mark.integration
def test_sprite_sheet_invalidates_when_only_texture_changes(tmp_path):
    entry = add_fixture(tmp_path)
    file = tmp_path / 'assets/synthetic.ExportJson'
    source_before = file.read_bytes()
    before_signature = animation_source_signature(tmp_path, file)
    before = complete_sheet(tmp_path, entry)['image']
    Image.new('RGBA', (96, 64), (255, 0, 0, 255)).save(tmp_path / 'assets/synthetic.png')
    assert file.read_bytes() == source_before
    assert animation_source_signature(tmp_path, file) != before_signature
    after = complete_sheet(tmp_path, entry)['image']
    assert after != before, 'A modified texture must not reuse the old raster sheet'
    assert after.startswith('data:image/png;base64,')
    assert base64.b64decode(after.split(',', 1)[1]).startswith(b'\x89PNG')


@pytest.mark.integration
def test_particle_texture_creation_and_repair_invalidate_the_armature_signature(tmp_path):
    assets = tmp_path / 'assets'
    assets.mkdir()
    source = assets / 'model.ExportJson'
    source.write_text(json.dumps({
        'armature_data': [{'name': 'model', 'bone_data': [{'name': 'puff', 'display_data': [
            {'displayType': 2, 'plist': 'emitter.plist'},
        ]}]}],
    }), encoding='utf-8')
    texture = assets / 'particles' / 'sprite.png'
    texture.parent.mkdir()
    (assets / 'emitter.plist').write_bytes(plistlib.dumps({
        'emitterType': 0, 'maxParticles': 1, 'particleLifespan': 1.0,
        'textureFileName': 'particles/SPRITE.PNG',
    }))
    missing = animation_source_signature(tmp_path, source)
    assert (str(texture.with_name('SPRITE.PNG')), -1, None) in missing
    texture.write_bytes(b"broken image")
    corrupt = animation_source_signature(tmp_path, source)
    assert corrupt != missing
    assert str(texture) in {path for path, _, _ in corrupt}
    with Image.new('RGBA', (8, 4), 'red') as image:
        image.save(texture)
    assert animation_source_signature(tmp_path, source) != corrupt


@pytest.mark.integration
@pytest.mark.compatibility
def test_atlas_sprite_reference_records_legacy_texture_mode(tmp_path):
    add_fixture(tmp_path)
    native = NativeBridge(tmp_path)
    try:
        reply = native.request('/api/atlas/open', {'path': 'assets/synthetic.plist'})
        assert reply['ok'], reply
        assert reply['data']['texture_mode'] == 'external'
        sprite = reply['data']['frames'][0]['name']
        plist_path = tmp_path / 'assets' / 'synthetic.plist'
        plist = plistlib.loads(plist_path.read_bytes())
        plist.setdefault('metadata', {})['realTextureFileName'] = 'SYNTHETIC.PNG'
        plist_path.write_bytes(plistlib.dumps(plist))
        source = {'type': 'plist_sprite', 'plist': './assets/synthetic.plist',
                  'sprite': sprite, 'texture': 'external'}
        preview = scene_image(tmp_path, 'image', {'source': source})
        assert preview['width'] > 0 and preview['height'] > 0
        direct = scene_image(tmp_path, 'image', {'file': './assets/SYNTHETIC.PNG'})
        assert direct['width'] > 0 and direct['height'] > 0
        source['texture'] = 'embedded'
        with pytest.raises(ValueError, match='格納方式'):
            scene_image(tmp_path, 'image', {'source': source})
        source['texture'] = 'external'
        plist['frames']['broken'] = {'frame': '{invalid}'}
        plist_path.write_bytes(plistlib.dumps(plist))
        with pytest.raises(ValueError, match='Invalid Scene atlas frame geometry'):
            scene_image(tmp_path, 'image', {'source': source})
    finally:
        native._close()


@pytest.mark.unit
def test_scene_rejects_mixed_uv_and_plist_descriptor():
    doc = {'version': 2, 'scene': 'test',
           'assets': {'ui': {'image': {'s': {'source': {'type': 'plist_sprite',
                   'plist': './assets/test.plist', 'sprite': 's', 'texture': 'external'},
                   'file': './assets/test.png', 'uv': {'u0': 0, 'v0': 0, 'u1': 1, 'v1': 1}}},
                   'button': {}}, 'animation': {}},
           'asset_order': ['ui.image.s']}
    assert any('併用' in issue['message'] for issue in bridge.validate_scene(doc))

@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_async_scene_save_preserves_changes_made_during_request(tmp_path):
    """Saving the older snapshot must not reset later edits to a 'saved' state."""
    sync_api = pytest.importorskip('playwright.sync_api')
    from server.native_html import build_html
    from support import fixture
    fixture(tmp_path)
    native = NativeBridge(tmp_path)
    with sync_api.sync_playwright() as pw:
        browser = pw.chromium.launch(headless=True, executable_path=chromium_path(),
                                     args=['--no-sandbox'])
        try:
            page = browser.new_page(viewport={'width': 1600, 'height': 960})
            exceptions = []
            page.on('pageerror', lambda error: exceptions.append(str(error)))
            page.expose_binding('native_request', lambda source, path, data=None: native.request(path, data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.wait_for_function('() => state.doc?.path === "out/scene/sample.json"')
            page.evaluate('''() => {
              const original=window.pywebview.api.request;
              window.__saveStarted=0;
              window.pywebview.api.request=async (path,data)=>{
                if(path==='/api/document/save'){
                  window.__saveStarted++;
                  await new Promise(resolve=>setTimeout(resolve,450));
                }
                return original(path,data);
              };
            }''')
            page.evaluate('() => {changeDoc(d=>{d.assets.ui.image.left.px=101});rerenderDoc()}')
            page.locator('[data-action=doc-save]').click()
            page.wait_for_function('() => window.__saveStarted===1')
            page.evaluate('changeDoc(d=>{d.assets.ui.image.left.px=202})')
            page.wait_for_function('''() => state.doc?.original?.assets?.ui?.image?.left?.px===101''',
                                   timeout=12000)
            current = page.evaluate('''() => ({
              dirty:state.dirty,
              current:state.doc.data.assets.ui.image.left.px,
              original:state.doc.original.assets.ui.image.left.px,
              hash:state.doc.hash
            })''')
            assert current['dirty'] is True, current
            assert current['current'] == 202 and current['original'] == 101
            saved_path = tmp_path / 'out/scene/sample.json'
            assert json.loads(saved_path.read_text(encoding='utf-8'))['assets']['ui']['image']['left']['px'] == 101
            page.wait_for_function('() => !document.querySelector("[data-action=doc-save]")?.disabled')
            page.locator('[data-action=doc-save]').click()
            page.wait_for_function('''() => state.doc?.original?.assets?.ui?.image?.left?.px===202''',
                                   timeout=12000)
            assert page.evaluate('state.dirty') is False
            assert json.loads(saved_path.read_text(encoding='utf-8'))['assets']['ui']['image']['left']['px'] == 202
            assert not exceptions, exceptions
        finally:
            browser.close()
            native._close()

@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_scene_undo_redo_updates_unsaved_state_against_saved_baseline(tmp_path):
    sync_api = pytest.importorskip('playwright.sync_api')
    from server.native_html import build_html
    from support import fixture
    fixture(tmp_path)
    native = NativeBridge(tmp_path)
    with sync_api.sync_playwright() as pw:
        browser = pw.chromium.launch(headless=True, executable_path=chromium_path(),
                                     args=['--no-sandbox'])
        try:
            page = browser.new_page()
            errors = []
            page.on('pageerror', lambda error: errors.append(str(error)))
            page.expose_binding('native_request', lambda source, path, data=None: native.request(path, data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(), wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.wait_for_function('() => state.doc?.data?.assets?.ui?.image?.left?.px===-300')
            statuses = page.evaluate('''() => {
              const record=()=>({dirty:state.dirty, px:state.doc.data.assets.ui.image.left.px});
              const steps=[record()];
              changeDoc(d=>{d.assets.ui.image.left.px=-100});steps.push(record());
              undoDoc();steps.push(record());
              redoDoc();steps.push(record());
              undoDoc();steps.push(record());
              return steps;
            }''')
            assert statuses == [
                {'dirty': False, 'px': -300},
                {'dirty': True, 'px': -100},
                {'dirty': False, 'px': -300},
                {'dirty': True, 'px': -100},
                {'dirty': False, 'px': -300},
            ]
            assert not errors, errors
        finally:
            browser.close()
            native._close()

@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_viewer_folder_browse_is_independent_of_global_1500_file_limit(tmp_path):
    sync_api = pytest.importorskip('playwright.sync_api')
    from server.native_html import build_html
    assets = tmp_path / 'assets'
    for index in range(66):
        (assets / f'directory_{index:02d}').mkdir(parents=True)
    many = assets / 'directory_00'
    for index in range(1510):
        (many / f'{index:04d}.plist').write_bytes(b'<plist/>')
    final = assets / 'directory_65' / 'last_visible.plist'
    final.write_bytes(b'<plist/>')
    native = NativeBridge(tmp_path)
    try:
        directories = native.request('/api/viewer/folder?directory=assets')
        assert directories['ok'], directories
        assert len(directories['data']['directories']) == 66
        # The browse feature must work regardless of how the optional global
        # index is implemented (bounded or paginated in a future release).
        with sync_api.sync_playwright() as pw:
            browser = pw.chromium.launch(headless=True, executable_path=chromium_path(),
                                         args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width': 1600, 'height': 960})
                errors = []
                page.on('pageerror', lambda error: errors.append(str(error)))
                page.expose_binding('native_request', lambda source, path, data=None: native.request(path, data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(), wait_until='domcontentloaded')
                page.locator('[data-route=atlas]').click()
                page.wait_for_function('''() => document.querySelectorAll('#file-list .viewer-folder').length===66''',
                                       timeout=15000)
                page.locator('[data-folder="assets/directory_65"]').click()
                page.wait_for_function('''() => !!document.querySelector('[data-file="assets/directory_65/last_visible.plist"]')''',
                                       timeout=10000)
                assert not errors, errors
            finally:
                browser.close()
    finally:
        native._close()
