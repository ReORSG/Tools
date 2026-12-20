"""Regressions for source preview, scene filename binding and audio administration."""
from __future__ import annotations

from browser_support import chromium_path

import json
import re
import shutil
import wave
from pathlib import Path

import pytest

from server.native_bridge import NativeBridge
from server.native_html import build_html
from server.scene_documents import scene_path, valid_scene_name
from server.scene_documents import read_preview_scene
from support import fixture, open_browser


def audio_fixture(root: Path):
    sample=root/'assets'/'click.wav'
    with wave.open(str(sample),'wb') as writer:
        writer.setnchannels(1)
        writer.setsampwidth(2)
        writer.setframerate(8000)
        writer.writeframes(b'\0\0'*16000)
    return sample


def request(bridge,endpoint,data):
    result=bridge.request(endpoint,data)
    assert result['ok'],result
    return result['data']


@pytest.mark.integration
def test_scene_bgm_selection_keeps_multiple_registrations_unselected(tmp_path):
    bridge=NativeBridge(tmp_path)
    try:
        audio_fixture(tmp_path)
        record={'file':'./assets/click.wav'}
        endpoint='/api/scene/bgm-preview'
        assert request(bridge,endpoint,{'bgm':{}}) is None
        registry={'first':record,'second':record}
        assert request(bridge,endpoint,{'bgm':registry}) is None
        automatic=request(bridge,endpoint,{'bgm':{'first':record}})
        selected=request(bridge,endpoint,{'bgm':registry,'name':'second',
                                          'playing':automatic['sha256']})
        assert selected['retain_bgm'] is True
        assert 'uri' not in selected
        assert not bridge.request(endpoint,{'bgm':registry,'name':'unknown'})['ok']
        (tmp_path / 'assets' / 'effect.hca').touch()
        for reply in (
            bridge.request('/api/audio/preview?scene=1&path=assets/EFFECT.HCA'),
            bridge.request(endpoint, {'bgm': {'first': {'file': './assets/EFFECT.HCA'}}}),
        ):
            assert not reply['ok']
            assert '外部デコーダー' in reply['detail']
    finally:
        bridge._close()


@pytest.mark.integration
def test_large_audio_preview_without_document_size_cap(tmp_path):
    import base64
    import hashlib
    bridge=NativeBridge(tmp_path)
    try:
        sample=tmp_path/'assets'/'long.wav'
        with wave.open(str(sample),'wb') as writer:
            writer.setnchannels(1)
            writer.setsampwidth(2)
            writer.setframerate(44100)
            writer.writeframes(bytes(33*1024*1024))
        original=sample.read_bytes()
        assert len(original)>32*1024*1024
        result=bridge.request('/api/files?kind=audio')
        assert result['ok'] and any(f['path']=='assets/long.wav' for f in result['data']['files'])
        result=bridge.request('/api/audio/preview?path=assets/long.wav')
        assert result['ok'], result.get('detail')
        data=result['data']
        assert data['sha256']==hashlib.sha256(original).hexdigest()
        from server import scene_logic
        assert scene_logic.call('retain-bgm', {
            'playing': data['sha256'], 'candidate': data['sha256'],
        }) is True
        assert scene_logic.call('retain-bgm', {
            'playing': '0' * 64, 'candidate': data['sha256'],
        }) is False
        header,payload=data['uri'].split(',',1)
        assert header=='data:audio/wav;base64'
        assert base64.b64decode(payload)==original
        assert sample.read_bytes()==original
    finally:
        bridge._close()


@pytest.mark.integration
def test_scene_filename_unique_from_scene_name_and_rename(tmp_path):
    doc=fixture(tmp_path)
    bridge=NativeBridge(tmp_path)
    source='out/scene/sample.json'
    original=request(bridge,'/api/document/open',{'tool':'scene','path':source})
    doc['scene']='new_title'
    saved=request(bridge,'/api/document/save',{'tool':'scene','path':source,'data':doc,
        'expected_sha256':original['sha256'],'overwrite':True})
    assert saved['path']=='out/scene/new_title.json'
    assert saved['renamed_from']==source
    assert not (tmp_path/source).exists()
    assert json.loads((tmp_path/saved['path']).read_text(encoding='utf-8'))['scene']=='new_title'
    assert request(bridge,'/api/document/open',{'tool':'scene','path':saved['path']})['sha256']==saved['sha256']
    assert valid_scene_name('test_123')
    assert valid_scene_name('a' * 120)
    assert not valid_scene_name('a' * 121)
    assert scene_path('test_123')=='out/scene/test_123.json'
    assert read_preview_scene(tmp_path, 'new_title')['data']['scene'] == 'new_title'
    for name in ('../new_title', 'scene_index', 'NEW_TITLE', 'aux', 'new.title'):
        with pytest.raises(ValueError):
            read_preview_scene(tmp_path, name)
    assert all(not valid_scene_name(name) for name in ('日本語_ABC-2.1','scene_index','ABC','a-b','1a'))
    assert all(not valid_scene_name(name) for name in ('../a','.','..','CON','aux.txt','a/2','a.', ''))
    bridge._close()


@pytest.mark.integration
def test_scene_rename_rejects_collisions_and_stale_source(tmp_path):
    doc=fixture(tmp_path)
    bridge=NativeBridge(tmp_path)
    current=request(bridge,'/api/document/open',{'tool':'scene','path':'out/scene/sample.json'})
    reserved=doc.copy();reserved['scene']='TARGET'
    # Existing legacy filename remains protected from accidental replacement.
    (tmp_path/'out/scene/TARGET.json').write_text(json.dumps(reserved), encoding='utf-8')
    doc['scene']='target'
    blocked=bridge.request('/api/document/save',{'tool':'scene','path':'out/scene/sample.json',
        'data':doc,'expected_sha256':current['sha256'],'overwrite':True})
    assert blocked['ok'] is False and '同名' in blocked['detail']
    assert (tmp_path/'out/scene/sample.json').exists()
    assert (tmp_path/'out/scene/TARGET.json').exists()
    doc['scene']='safe'
    blocked=bridge.request('/api/document/save',{'tool':'scene','path':'out/scene/sample.json',
        'data':doc,'expected_sha256':'0'*64,'overwrite':True})
    assert blocked['ok'] is False and '外部' in blocked['detail']
    bridge._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(),reason='Chromium unavailable')
def test_scene_browser_rename_preview_and_audio(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    scene=fixture(tmp_path)
    original_audio=audio_fixture(tmp_path)
    assets=tmp_path/'assets'
    many=assets/'audio';many.mkdir()
    for i in range(1510):
        (many/f'audio_{i:04d}.hca').touch()
    deep=assets.joinpath(*(['z']*9));deep.mkdir(parents=True)
    replacement=deep/'replacement.wav';shutil.copyfile(original_audio,replacement)
    theme=assets/'theme_new.wav';shutil.copyfile(original_audio,theme)
    replacement_path=replacement.relative_to(tmp_path).as_posix()
    scene['assets']['se']={'tap':{'file':'./assets/click.wav'}}
    scene['assets']['bgm']={'theme':{'file':'./assets/click.wav'}}
    scene['assets']['ui']['button']['start']['se']='tap'
    scene['critical'].append('se.tap')
    scene['prefetch']=['bgm.theme','se.tap']
    scene['assets']['animation']['event']={'file':'./assets/missing.ExportJson','key':'wait','px':0,'py':0,'se':'tap'}
    (tmp_path/'out/scene/sample.json').write_text(json.dumps(scene),encoding='utf-8')
    bridge=NativeBridge(tmp_path)
    with pw.sync_playwright() as driver:
        browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox','--autoplay-policy=no-user-gesture-required'])
        try:
            page=browser.new_page(viewport={'width':1400,'height':900})
            failures=[];console=[]
            page.on('pageerror',lambda error:failures.append(str(error)))
            page.on('console',lambda message:console.append(message.text) if message.type=='error' else None)
            page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-file="out/scene/sample.json"]').click()
            page.locator('[data-action=scene-library]').click()
            expect(page.locator('#scene-library-image')).to_have_attribute('src',re.compile(r'^data:image/png;base64,'),timeout=10000)
            assert page.locator('#scene-library-status').inner_text()=='120 × 60 px'
            page.locator('#modal-host [data-action=submit]').click()
            page.locator('[data-action=scene-bg]').click()
            expect(page.locator('#background-thumb')).to_have_attribute('src',re.compile(r'^data:image/png;base64,'))
            page.locator('#modal-host [data-action=cancel]').click()
            page.locator('[data-action=scene-add]').click()
            expect(page.locator('#new-asset-thumb')).to_have_attribute('src',re.compile(r'^data:image/png;base64,'))
            page.locator('#modal-host [data-action=cancel]').click()
            page.locator('[data-action=scene-audio]').click()
            expect(page.locator('#scene-audio-edit-title')).to_have_text('BGM / theme')
            expect(page.locator('#audio-file-count')).to_contain_text('1513件')
            expect(page.locator('#scene-audio-apply')).to_be_disabled()
            # Page traversal must not alter the selected existing file.
            page.locator('#scene-audio-prev').click()
            expect(page.locator('#audio-file option')).to_have_count(50)
            expect(page.locator('#scene-audio-candidate')).to_have_text('assets/click.wav')
            page.locator('#scene-audio-next').click()
            page.locator('#audio-filter').fill('theme_new.wav')
            expect(page.locator('#scene-audio-candidate')).to_have_text('assets/click.wav')
            page.locator('#audio-file').select_option('assets/theme_new.wav')
            expect(page.locator('#scene-audio-apply')).to_have_text('音源を差し替え')
            assert page.evaluate('state.doc.data.assets.bgm.theme.file')=='./assets/click.wav'
            page.locator('#scene-audio-preview-candidate').click()
            expect(page.locator('#scene-audio-player')).to_have_attribute('src',re.compile(r'^data:audio/wav;base64,'))
            # A compact viewport must keep the selected path and apply action on screen.
            page.set_viewport_size({'width':760,'height':650})
            expect(page.locator('#scene-audio-candidate')).to_be_in_viewport(ratio=1)
            expect(page.locator('#scene-audio-apply')).to_be_in_viewport(ratio=1)
            page.locator('#scene-audio-apply').click()
            page.set_viewport_size({'width':1400,'height':900})
            assert page.evaluate('state.doc.data.assets.bgm.theme.file')=='./assets/theme_new.wav'
            assert 'bgm.theme' in page.evaluate('state.doc.data.prefetch')
            expect(page.locator('#scene-audio-edit-title')).to_have_text('BGM / theme')
            page.locator('#scene-audio-se').click()
            expect(page.locator('#scene-audio-edit-title')).to_have_text('SE / tap')
            page.locator('#scene-audio-preview-current').click()
            expect(page.locator('#scene-audio-player')).to_have_attribute('src',re.compile(r'^data:audio/wav;base64,'),timeout=10000)
            # Observe the browser actually decode and advance local WAV playback;
            # setting an audio src alone is not sufficient to prove playback.
            page.wait_for_function('''() => {
                const audio = document.querySelector('#scene-audio-player');
                return audio && audio.readyState >= 2 && audio.currentTime > 0.05;
            }''', timeout=10000)
            assert page.locator('#scene-audio-status').inner_text().startswith('se.tap')
            page.locator('#scene-audio-stop').click()
            page.locator('#audio-filter').fill('replacement.wav')
            expect(page.locator('#audio-file-count')).to_have_text('1～1 / 1件')
            page.locator('#audio-file').select_option(replacement_path)
            page.locator('#audio-filter').fill('nonexistent')
            expect(page.locator('#scene-audio-candidate')).to_have_text(replacement_path)
            page.locator('#scene-audio-preview-candidate').click()
            expect(page.locator('#scene-audio-player')).to_have_attribute('src',re.compile(r'^data:audio/wav;base64,'))
            page.locator('#audio-name').fill('Click-new.1')
            page.locator('#scene-audio-apply').click()
            # Rename all UI, animation and preload references; do not rename the source file.
            edited=page.evaluate('state.doc.data')
            assert edited['assets']['se']=={'Click-new.1':{'file':'./'+replacement_path}}
            assert edited['assets']['ui']['button']['start']['se']=='Click-new.1'
            assert edited['assets']['animation']['event']['se']=='Click-new.1'
            assert 'se.Click-new.1' in edited['critical'] and 'se.Click-new.1' in edited['prefetch']
            expect(page.locator('#audio-file')).to_be_visible()
            page.locator('#scene-audio-new').click()
            page.locator('#audio-filter').fill('click.wav')
            page.locator('#audio-file').select_option('assets/click.wav')
            expect(page.locator('#audio-name')).to_have_value('click')
            page.locator('#scene-audio-apply').click()
            assert 'click' in page.evaluate('Object.keys(state.doc.data.assets.se)')
            page.once('dialog',lambda prompt:prompt.accept())
            page.locator('#scene-audio-delete').click()
            assert page.evaluate('state.doc.data.assets.se')==edited['assets']['se']
            page.locator('#audio-filter').fill('click.wav')
            page.locator('#audio-file').select_option('assets/click.wav')
            # Cancel discarding first, then confirm; neither operation modifies the scene.
            page.once('dialog',lambda prompt:prompt.dismiss())
            page.keyboard.press('Escape')
            expect(page.locator('#scene-audio-candidate')).to_have_text('assets/click.wav')
            assert page.evaluate('state.doc.data.assets.se')==edited['assets']['se']
            page.locator('#scene-audio-preview-current').click()
            expect(page.locator('#scene-audio-player')).to_have_attribute('src',re.compile(r'^data:audio/wav;base64,'))
            page.evaluate("window.__managerPlayer=document.querySelector('#scene-audio-player')")
            page.once('dialog',lambda prompt:prompt.accept())
            page.locator('#modal-host [data-action=submit]').click()
            assert page.evaluate('window.__managerPlayer.paused && !window.__managerPlayer.hasAttribute("src")')
            page.locator('[data-pick="button/start"]').click()
            expect(page.locator('#scene-animation-se')).to_have_value('Click-new.1')
            page.locator('#scene-animation-se').select_option('')
            assert 'se' not in page.evaluate('state.doc.data.assets.ui.button.start')
            page.locator('#scene-animation-se').select_option('Click-new.1')
            expect(page.locator('#scene-preview-bgm')).to_have_value('theme')
            page.evaluate('() => {const NativeAudio=window.Audio;window.Audio=function(url){const player=new NativeAudio(url);window.__bgmPlayer=player;return player;};}')
            page.locator('#scene-bgm-play').click()
            page.wait_for_function('() => window.__bgmPlayer?.currentTime > 0.05')
            assert page.evaluate('window.__bgmPlayer.loop')
            page.evaluate('() => {window.__firstBgmPlayer=window.__bgmPlayer;state.doc.data.assets.bgm.same={file:"./assets/click.wav"};state.doc.data.assets.bgm.broken={file:"./assets/audio/audio_0000.hca"};const select=document.querySelector("#scene-preview-bgm");select.add(new Option("same","same"));select.add(new Option("broken","broken"));}')
            page.locator('#scene-preview-bgm').select_option('same')
            assert page.evaluate('!window.__firstBgmPlayer.paused')
            page.locator('#scene-bgm-play').click()
            expect(page.locator('#scene-bgm-status')).to_have_text('BGM: same')
            assert page.evaluate('window.__bgmPlayer===window.__firstBgmPlayer && !window.__firstBgmPlayer.paused')
            page.locator('#scene-preview-bgm').select_option('broken')
            page.locator('#scene-bgm-play').click()
            expect(page.locator('#scene-bgm-status')).to_have_text('BGM: same')
            assert page.evaluate('!window.__firstBgmPlayer.paused')
            page.locator('#scene-bgm-volume').fill('42')
            assert page.evaluate('window.__bgmPlayer.volume')==0.42
            assert page.evaluate('''() => {
                const bytes = Uint8Array.from(atob(window.__SCENE_PREVIEW_WASM_B64__),
                    char => char.charCodeAt(0));
                const slots = new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports;
                const reserve = () => {
                    const name = new TextEncoder().encode('preview-test');
                    const ptr = slots.preview_layout_buffer(name.length);
                    new Uint8Array(slots.memory.buffer, ptr, name.length).set(name);
                    return slots.reserve_effect();
                };
                const old = reserve();
                slots.clear_effects();
                const active = Array.from({length: 5}, reserve);
                slots.release_effect(old);
                const rejected = reserve();
                slots.release_effect(active[0]);
                return active.every(Boolean) && rejected === 0 && reserve() !== 0;
            }''')
            page.locator('#scene-bgm-stop').click()
            assert page.evaluate('window.__bgmPlayer.paused')
            assert 'volume' not in page.evaluate('state.doc.data.assets.bgm.theme')
            page.evaluate('delete state.doc.data.assets.bgm.same;delete state.doc.data.assets.bgm.broken')
            assert json.loads((tmp_path/'out/scene/sample.json').read_text(encoding='utf8'))['assets']['bgm']['theme']['file']=='./assets/click.wav'
            # Synthetic animation has no real source; remove it before persistence validation.
            page.evaluate('delete state.doc.data.assets.animation.event')
            page.locator('#scene-name').fill('different')
            page.locator('#scene-name').dispatch_event('change')
            expect(page.locator('#scene-filename')).to_have_text('保存先: out/scene/different.json')
            page.locator('[data-action=doc-save]').click()
            expect(page.locator('[data-action=doc-save]')).to_be_disabled()
            assert (tmp_path/'out/scene/different.json').exists()
            assert not (tmp_path/'out/scene/sample.json').exists()
            reopened=json.loads((tmp_path/'out/scene/different.json').read_text(encoding='utf-8'))
            assert reopened['assets']['se']==edited['assets']['se']
            assert reopened['assets']['bgm']=={'theme':{'file':'./assets/theme_new.wav'}}
            assert original_audio.exists() and replacement.exists() and theme.exists()
            assert not failures,failures
            assert not any('Content Security Policy' in entry and 'media' in entry for entry in console),console
        finally:
            browser.close()
            bridge._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(),reason='Chromium unavailable')
def test_large_bgm_preview_playback(tmp_path):
    scene=fixture(tmp_path)
    source=tmp_path/'assets'/'long.wav'
    with wave.open(str(source),'wb') as writer:
        writer.setnchannels(1)
        writer.setsampwidth(2)
        writer.setframerate(44100)
        writer.writeframes(bytes(33*1024*1024))
    scene['assets']['bgm']={'long':{'file':'./assets/long.wav'}}
    (tmp_path/'out/scene/sample.json').write_text(json.dumps(scene),encoding='utf-8')
    native,pw,browser,page,errors,requests=open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/sample.json"]').click()
        page.evaluate("""() => {const NativeAudio=window.Audio;
            window.Audio=function(url){const player=new NativeAudio(url);window.__largeBgm=player;return player;};}""")
        page.locator('#scene-bgm-play').click()
        page.wait_for_function('() => window.__largeBgm?.currentTime > 0.05',timeout=60000)
        assert page.evaluate('window.__largeBgm.loop && !window.__largeBgm.paused')
        page.locator('#scene-bgm-stop').click()
        assert page.evaluate('window.__largeBgm.paused && !window.__largeBgm.hasAttribute("src")')
        assert not errors,errors
        assert not requests,requests
    finally:
        browser.close();pw.stop();native._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(),reason='Chromium unavailable')
def test_new_scene_prompts_for_unique_name(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    fixture(tmp_path)
    bridge=NativeBridge(tmp_path)
    with pw.sync_playwright() as driver:
        browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
        try:
            page=browser.new_page(viewport={'width':1400,'height':900})
            page.expose_binding('native_request',lambda src,path,data=None:bridge.request(path,data))
            page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
            page.set_content(build_html(),wait_until='domcontentloaded')
            page.locator('[data-route=scene]').click()
            page.locator('[data-action=new-scene]').click()
            expect(page.locator('#new-scene-name')).to_be_visible()
            page.locator('#new-scene-name').fill('sample')
            page.locator('#modal-host [data-action=submit]').click()
            expect(page.locator('#new-scene-name')).to_be_visible()
            page.locator('#new-scene-name').fill('fresh_scene')
            page.locator('#modal-host [data-action=submit]').click()
            expect(page.locator('#scene-name')).to_have_value('fresh_scene')
            page.locator('[data-action=doc-save]').click()
            assert (tmp_path/'out/scene/fresh_scene.json').exists()
            assert not (tmp_path/'out/scene/new_scene.json').exists()
        finally:
            browser.close()
            bridge._close()
