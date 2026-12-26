"""Preview visibility parity with the original Tk SceneEditor's state evaluator."""
from __future__ import annotations

import json

import pytest

from support import CHROME, canvas_xy, create_scene, open_browser


def install_scene(tmp_path, data):
    target = tmp_path / 'out/scene/toggle.json'
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(json.dumps(data, ensure_ascii=False), encoding='utf-8')


def open_scene(tmp_path):
    native, playwright, browser, page, errors, requests = open_browser(tmp_path)
    page.locator('[data-route=scene]').click()
    page.locator('[data-file="out/scene/toggle.json"]').click()
    page.locator('#scene-preview').wait_for()
    return native, playwright, browser, page, errors, requests


def close_scene(native, playwright, browser):
    browser.close()
    playwright.stop()
    native._close()


def viewport_state(page):
    return page.evaluate('SceneStudio.previewState()')


@pytest.mark.browser
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_toggle_hide_show_and_scroll_gate_follow_initial_and_current_state(tmp_path):
    scene = create_scene(tmp_path)
    left = scene['assets']['ui']['toggle button']['left']
    left['events'] = [
        {'type':'hide','target':'ui.image.under'},
        {'type':'show','asset':{
            'group':'image', 'name':'event_picture', 'layer':1,
            'data':{'file':'./assets/two.png','px':550,'py':0,'sx':1,'sy':1,'rotate':0},
        }},
        {'type':'show_scroll_group','group':'list'},
    ]
    install_scene(tmp_path, scene)
    native, playwright, browser, page, errors, requests = open_scene(tmp_path)
    try:
        initial = viewport_state(page)
        assert 'ui.image.under' not in initial['visible']
        assert 'ui.image.event_picture' in initial['visible']
        assert 'list' in initial['visibleGroups']
        # Verify the actual rendered canvas, not only the internal state.
        # Under is a red texture; the event image at x=550 is blue.
        pixel = '''() => Array.from(document.querySelector('#scene-preview').getContext('2d').getImageData(640,360,1,1).data)'''
        event_pixel = '''() => Array.from(document.querySelector('#scene-preview').getContext('2d').getImageData(1190,360,1,1).data)'''
        page.wait_for_function('''() => document.querySelector('#scene-preview').getContext('2d').getImageData(1190,360,1,1).data[2] > 150''')
        assert page.evaluate(pixel)[:3] != [230,90,70]
        assert page.evaluate(event_pixel)[:3] == [80,160,230]
        # Switching exclusive group to right turns the left toggle OFF. All its
        # hide, show and scroll events must be withdrawn in the very next draw.
        page.mouse.click(*canvas_xy(page,-100,0))
        off = viewport_state(page)
        assert 'ui.image.under' in off['visible']
        assert 'ui.image.event_picture' not in off['visible']
        assert 'list' not in off['visibleGroups']
        assert 'ui.image.scrolled' not in off['visible']
        page.wait_for_function('''() => document.querySelector('#scene-preview').getContext('2d').getImageData(640,360,1,1).data[0] === 230''')
        assert page.evaluate(pixel)[:3] == [230,90,70]
        assert page.evaluate(event_pixel)[:3] != [80,160,230]
        page.mouse.click(*canvas_xy(page,-250,0))
        restored = viewport_state(page)
        assert 'ui.image.under' not in restored['visible']
        assert 'ui.image.event_picture' in restored['visible']
        assert 'list' in restored['visibleGroups']
        assert not errors, errors
        assert not requests, requests
    finally:
        close_scene(native, playwright, browser)


@pytest.mark.browser
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_independent_toggle_removes_hide_effect_on_off(tmp_path):
    scene = create_scene(tmp_path)
    toggle = scene['assets']['ui']['toggle button']['left']
    del toggle['group']
    del scene['assets']['ui']['toggle button']['right']['group']
    toggle['events'] = [{'type':'hide','target':'ui.image.under'}]
    install_scene(tmp_path, scene)
    native, playwright, browser, page, errors, _ = open_scene(tmp_path)
    try:
        assert 'ui.image.under' not in viewport_state(page)['visible']
        page.mouse.click(*canvas_xy(page,-250,0))
        assert 'ui.image.under' in viewport_state(page)['visible']
        page.mouse.click(*canvas_xy(page,-250,0))
        assert 'ui.image.under' not in viewport_state(page)['visible']
        assert not errors, errors
    finally:
        close_scene(native, playwright, browser)


@pytest.mark.browser
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_nested_toggle_visibility_respects_hidden_owner(tmp_path):
    scene = create_scene(tmp_path)
    left = scene['assets']['ui']['toggle button']['left']
    left['events'] = [{'type':'show','asset':{
        'group':'toggle button','name':'nested','data':{
            'px':550,'py':0,'sx':1,'sy':1,'rotate':0,'default':'on',
            'state': left['state'],
            'events':[{'type':'hide','target':'ui.image.under'}],
        }
    }}]
    install_scene(tmp_path, scene)
    native, playwright, browser, page, errors, _ = open_scene(tmp_path)
    try:
        assert 'ui.image.under' not in viewport_state(page)['visible']
        assert 'ui.toggle button.nested' in viewport_state(page)['visible']
        page.mouse.click(*canvas_xy(page,-100,0))
        assert 'ui.image.under' in viewport_state(page)['visible']
        assert 'ui.toggle button.nested' not in viewport_state(page)['visible']
        assert not errors, errors
    finally:
        close_scene(native, playwright, browser)


@pytest.mark.browser
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_normal_button_scroll_event_is_latched(tmp_path):
    scene = create_scene(tmp_path)
    button = scene['assets']['ui']['button']['sound']
    button['events'] = [{'type':'show_scroll_group','group':'list'}]
    install_scene(tmp_path, scene)
    native, playwright, browser, page, errors, _ = open_scene(tmp_path)
    try:
        assert 'list' not in viewport_state(page)['visibleGroups']
        page.mouse.click(*canvas_xy(page,0,-200))
        assert 'list' in viewport_state(page)['visibleGroups']
        assert not errors, errors
    finally:
        close_scene(native, playwright, browser)

@pytest.mark.browser
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_noop_change_does_not_add_history_or_discard_redo(tmp_path):
    scene=create_scene(tmp_path)
    install_scene(tmp_path,scene)
    native, playwright, browser, page, errors, _=open_scene(tmp_path)
    try:
        value=page.evaluate('''() => {
          const before=state.history.length;
          changeDoc(data=>{data.assets.ui.image.under.px=0});
          return {before, after:state.history.length};
        }''')
        assert value['before']==value['after']
        page.evaluate('changeDoc(data=>{data.assets.ui.image.under.px=10})')
        assert page.evaluate('state.history.length')==1
        page.evaluate('undoDoc()')
        assert page.evaluate('state.doc.data.assets.ui.image.under.px')==0
        assert page.evaluate('state.future.length')==1
        page.evaluate('changeDoc(data=>{data.assets.ui.image.under.px=0})')
        assert page.evaluate('state.future.length')==1
        page.evaluate('redoDoc()')
        assert page.evaluate('state.doc.data.assets.ui.image.under.px')==10
        assert not errors,errors
    finally:
        close_scene(native, playwright, browser)
