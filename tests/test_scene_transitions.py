"""Scene transition authoring, preserving the existing v2 client contract."""
import copy
import json

import pytest

from browser_support import chromium_path
from server.native_bridge import NativeBridge
from server.native_html import build_html
from server.scene_features import validate_interactions, validate_transition
from support import fixture


@pytest.mark.unit
@pytest.mark.parametrize('value,valid', [
    ({'mode':'normal','scene':'home'}, True),
    ({'mode':'normal','scene':'home.json'}, False),
    ({'mode':'normal','scene':'scene_index'}, False),
    ({'mode':'normal','scene':'con'}, False),
    (None, False),
    ({'mode':'conditional','routes':[{'condition':'is_ready','scene':'home'}]}, True),
    ({'mode':'conditional','routes':[{'condition':'ready2','scene':'home'}]}, False),
    ({'mode':'conditional','routes':[{'condition':'ready','scene':'home'}]*2}, False),
    ({'mode':'conditional','routes':[]}, False),
    ({'mode':'conditional','routes':[{'condition':'a'*i,'scene':'home'} for i in range(1,65)]}, True),
    ({'mode':'conditional','routes':[{'condition':'a'*i,'scene':'home'} for i in range(1,66)]}, False),
])
def test_transition_contract(value, valid):
    issues=[]
    validate_transition(value, 'button', issues)
    assert (not issues) is valid


@pytest.mark.unit
def test_embedded_transition_is_checked_before_preview():
    child = {'transition': {'mode': 'normal', 'scene': 'invalid.json'}}
    asset = {'group': 'button', 'name': 'child', 'layer': 1, 'data': child}
    document = {'assets': {'ui': {'toggle button': {
        'menu': {'events': [{'type': 'show', 'asset': asset}]},
    }}}}
    assert any('ui.button.child' in issue['message'] for issue in validate_interactions(document))
    child['transition']['scene'] = 'home'
    assert not validate_interactions(document)
    child['action'] = 'start'
    assert any('Action' in issue['message'] for issue in validate_interactions(document))
    child.pop('action')
    asset['group'] = 'image'
    assert any('ui.image.child' in issue['message'] for issue in validate_interactions(document))


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromiumがありません')
def test_browser_transition_register_edit_remove_and_save(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    doc=fixture(tmp_path)
    # Keep scroll events and the appearance extension across independent edits.
    button=doc['assets']['ui']['button']['start']
    button['press_scale']=.8
    button['events']=[{'type':'show_scroll_group','group':'list'}]
    doc['scroll_groups']={'list':{'px':0,'py':0,'width':100,'height':100,'scroll_x':False,'scroll_y':True,'members':['ui.image.left']}}
    path=tmp_path/'out/scene/sample.json'
    path.write_text(json.dumps(doc),encoding='utf-8')
    for name in ('home','result'):
        other=copy.deepcopy(doc);other['scene']=name
        (path.parent/f'{name}.json').write_text(json.dumps(other),encoding='utf-8')
    native=NativeBridge(tmp_path)
    try:
        with pw.sync_playwright() as driver:
            browser=driver.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1600,'height':1000})
                errors=[];page.on('pageerror',lambda e:errors.append(str(e)))
                page.expose_binding('native_request',lambda source,p,d=None:native.request(p,d))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=scene]').click()
                page.locator('[data-file="out/scene/sample.json"]').click()
                page.locator('[data-pick="button/start"]').click()
                entry=page.locator('[data-action=scene-transition]')
                apply=page.locator('#modal-host [data-action=submit]')
                cancel=page.locator('#modal-host [data-action=cancel]')
                mode=page.locator('#scene-action-mode')
                current=lambda:page.evaluate('state.doc.data.assets.ui.button.start')
                expect(entry).to_have_text('シーン遷移を登録')
                entry.click();mode.select_option('normal')
                expect(page.locator('#scene-transition-saved option[value=home]')).to_have_count(1)
                page.locator('#scene-transition-saved').select_option('home')
                page.locator('#scene-transition-pick').click()
                expect(page.locator('#scene-action-target')).to_have_value('home')
                apply.click();expect(page.locator('#modal-host .dialog')).to_have_count(0)
                assert current()['transition']=={'mode':'normal','scene':'home'}
                expect(page.locator('#scene-transition-summary')).to_contain_text('home')
                entry.click();page.locator('#scene-action-target').fill('invalid.json');apply.click()
                expect(page.locator('.dialog-error')).to_contain_text('遷移先シーン名')
                assert current()['transition']['scene']=='home'
                page.locator('#scene-action-target').fill('result');cancel.click()
                assert current()['transition']['scene']=='home'
                entry.click();mode.select_option('conditional')
                page.locator('#scene-condition-0').fill('ready')
                page.locator('#scene-destination-0').fill('home')
                page.locator('#scene-transition-add').click()
                page.locator('#scene-condition-1').fill('ready')
                page.locator('#scene-destination-1').fill('result')
                apply.click();expect(page.locator('.dialog-error')).to_contain_text('重複')
                page.locator('#scene-condition-1').fill('failed')
                page.locator('#scene-transition-saved').select_option('result')
                page.locator('#scene-transition-pick-target').select_option('1')
                page.locator('#scene-transition-pick').click()
                page.locator('[data-route-move="1,-1"]').click()
                expect(page.locator('#scene-condition-0')).to_have_value('failed')
                apply.click();expect(page.locator('#modal-host .dialog')).to_have_count(0)
                conditional={'mode':'conditional','routes':[{'condition':'failed','scene':'result'},{'condition':'ready','scene':'home'}]}
                assert current()['transition']==conditional
                assert current()['events']==button['events'] and current()['press_scale']==.8
                page.locator('[data-action=doc-undo]').click()
                assert current()['transition']['scene']=='home'
                page.locator('[data-action=doc-redo]').click()
                assert current()['transition']==conditional
                # Shared existing editor reflects and retains the same values.
                page.locator('[data-action=scene-actions]').click()
                expect(page.locator('#scene-condition-0')).to_have_value('failed')
                expect(page.locator('#scene-destination-1')).to_have_value('home')
                apply.click();expect(page.locator('#modal-host .dialog')).to_have_count(0)
                page.locator('[data-action=doc-save]').click()
                expect(page.locator('[data-action=doc-save]')).to_be_disabled()
                assert json.loads(path.read_text())['assets']['ui']['button']['start']['transition']==conditional
                # Reopen another scene then this one to exercise persisted data.
                page.locator('[data-file="out/scene/home.json"]').click()
                page.locator('[data-file="out/scene/sample.json"]').click()
                page.locator('[data-pick="button/start"]').click()
                entry.click();expect(page.locator('#scene-condition-0')).to_have_value('failed')
                page.locator('[data-route-remove="0"]').click()
                expect(page.locator('#scene-condition-0')).to_have_value('ready')
                mode.select_option('none');apply.click();expect(page.locator('#modal-host .dialog')).to_have_count(0)
                assert 'transition' not in current()
                page.locator('[data-action=doc-save]').click()
                expect(page.locator('[data-action=doc-save]')).to_be_disabled()
                saved=json.loads(path.read_text())['assets']['ui']['button']['start']
                assert saved==button
                # Background action shares editor but remains explicitly enabled.
                page.locator('[data-action=scene-background-action]').click()
                page.locator('#scene-background-enable').check();mode.select_option('normal')
                page.locator('#scene-action-target').fill('home');apply.click()
                expect(page.locator('#modal-host .dialog')).to_have_count(0)
                assert page.evaluate('state.doc.data.assets.background.main.button.transition')=={'mode':'normal','scene':'home'}
                page.locator('[data-pick="toggle button/switch"]').click()
                expect(entry).to_have_count(0)
                assert not errors,errors
            finally:
                browser.close()
    finally:
        native._close()
