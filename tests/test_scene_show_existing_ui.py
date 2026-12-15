"""Browser regression for selecting existing assets in the toggle event dialog."""
from __future__ import annotations

from copy import deepcopy
import json

import pytest

from server.bridge import validate_scene
from support import CHROME, canvas_xy, create_scene, open_browser


@pytest.mark.browser
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_show_existing_ui_toggle_switch_and_save(tmp_path):
    from playwright.sync_api import expect

    scene = create_scene(tmp_path)
    scene['asset_order'].append('ui.image.scrolled_far')
    assert not validate_scene(scene)
    original = deepcopy(scene)
    path = tmp_path/'out/scene/test.json'
    path.parent.mkdir(parents=True)
    path.write_text(json.dumps(scene, ensure_ascii=False), encoding='utf-8')
    native, pw, browser, page, errors, requests = open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/test.json"]').click()
        dialog = page.locator('#modal-host .dialog')

        def open_events(name):
            page.locator(f'[data-pick="toggle button/{name}"]').click()
            page.locator('[data-action=scene-actions]').click()
            expect(dialog).to_be_visible()
            dialog.locator('#scene-add-type').select_option('show_existing')
            expect(dialog.locator('#scene-existing-event-help')).to_be_visible()
            expect(dialog.locator('#scene-event-source')).to_be_hidden()
            expect(dialog.locator('#scene-add-target')).to_be_visible()
            expect(dialog.locator(f'#scene-add-target option[value="ui.toggle button.{name}"]')).to_have_count(0)

        def append(target):
            dialog.locator('#scene-add-target').select_option(target)
            dialog.locator('#scene-action-add').click()
            expect(dialog.locator('#scene-action-list')).to_contain_text(target)

        def apply():
            dialog.locator('[data-action=submit]').click()
            expect(dialog).to_have_count(0)

        open_events('left')
        append('ui.image.under')
        # No duplicated event or asset when a target is reselected.
        dialog.locator('#scene-action-add').click()
        expect(dialog.locator('.dialog-error')).to_contain_text('登録済み')
        expect(dialog.locator('#scene-action-list .scene-event-row')).to_have_count(1)
        dialog.locator('[data-action=cancel]').click()
        assert page.evaluate('state.doc.data') == original

        open_events('left')
        append('ui.image.under')
        apply()
        open_events('right')
        append('ui.image.over')
        apply()
        new = page.evaluate('state.doc.data')
        expected = deepcopy(original)
        expected['assets']['ui']['toggle button']['left']['events'] = [
            {'type': 'show_existing', 'target': 'ui.image.under'}]
        expected['assets']['ui']['toggle button']['right']['events'] = [
            {'type': 'show_existing', 'target': 'ui.image.over'}]
        assert new == expected and not validate_scene(new)
        assert page.evaluate("SceneStudio.previewState().visible.includes('ui.image.under')")
        assert not page.evaluate("SceneStudio.previewState().visible.includes('ui.image.over')")
        # New visibility changes the actual canvas pixels, not only data.
        pixel = '''() => Array.from(document.querySelector('#scene-preview').getContext('2d').getImageData(640,360,1,1).data)'''
        page.wait_for_function("() => document.querySelector('#scene-preview').getContext('2d').getImageData(640,360,1,1).data[0] === 230")
        assert page.evaluate(pixel)[:3] == [230, 90, 70]
        page.mouse.click(*canvas_xy(page, -100, 0))
        page.wait_for_function("() => SceneStudio.previewState().visible.includes('ui.image.over')")
        assert not page.evaluate("SceneStudio.previewState().visible.includes('ui.image.under')")
        page.wait_for_function("() => document.querySelector('#scene-preview').getContext('2d').getImageData(640,360,1,1).data[0] !== 230")
        page.mouse.click(*canvas_xy(page, -250, 0))
        assert page.evaluate("SceneStudio.previewState().visible.includes('ui.image.under')")

        page.locator('[data-action=doc-undo]').click()
        assert 'events' not in page.evaluate("state.doc.data.assets.ui['toggle button'].right")
        page.locator('[data-action=doc-redo]').click()
        assert page.evaluate('state.doc.data') == expected
        page.locator('[data-action=doc-save]').click()
        expect(page.locator('#scene-save-status')).to_have_text('保存済み')
        assert json.loads(path.read_text(encoding='utf-8')) == expected
        assert not errors, errors
        assert not requests, requests
    finally:
        browser.close()
        pw.stop()
        native._close()
