"""Existing toggle grouping, initial state, preview and persistence."""
from __future__ import annotations

from copy import deepcopy
import json
from pathlib import Path
import shutil
import subprocess

import pytest

from server.bridge import validate_scene
from support import CHROME, canvas_xy, create_scene, open_browser


@pytest.mark.node
@pytest.mark.unit
@pytest.mark.skipif(not shutil.which('node'), reason='Node.jsがありません')
def test_toggle_grouping_logic():
    script = Path(__file__).with_name('scene_toggle_grouping.test.cjs')
    subprocess.run(['node', '--test', str(script)], check=True, timeout=20)


@pytest.mark.browser
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_existing_toggle_group_conversion_and_persistence(tmp_path):
    from playwright.sync_api import expect

    scene = create_scene(tmp_path)
    toggles = scene['assets']['ui']['toggle button']
    for item in toggles.values():
        item.pop('group')
        item['default'] = 'on'
    toggles['left']['events'] = [{'type': 'hide', 'target': 'ui.image.under'}]
    toggles['third'] = deepcopy(toggles['right'])
    toggles['third'].update(px=200, py=0, default='off')
    scene['asset_order'] += ['ui.image.scrolled_far', 'ui.toggle button.third']
    scene['critical'] = ['ui.toggle button.left']
    scene['prefetch'] = ['ui.toggle button.third']
    original = deepcopy(scene)
    assert not validate_scene(scene)
    target = tmp_path / 'out/scene/test.json'
    target.parent.mkdir(parents=True)
    target.write_text(json.dumps(scene, ensure_ascii=False), encoding='utf-8')
    native, pw, browser, page, errors, requests = open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/test.json"]').click()
        dialog = page.locator('#modal-host .dialog')

        def read():
            return page.evaluate('state.doc.data')

        def pick(name):
            page.locator(f'[data-pick="toggle button/{name}"]').click()

        def member(name):
            return dialog.locator(f'[data-toggle-member][value="{name}"]')

        def apply():
            dialog.locator('[data-action=submit]').click()
            expect(dialog).to_have_count(0)

        def open_settings():
            page.locator('[data-action=scene-toggle-grouping]').click()
            expect(dialog).to_be_visible()

        # A single existing toggle can open the editor; 1-member groups are rejected.
        pick('left')
        open_settings()
        expect(member('left')).to_be_checked()
        dialog.locator('[data-action=submit]').click()
        expect(dialog.locator('.dialog-error')).to_contain_text('2個以上')
        assert read() == original
        dialog.locator('[data-action=cancel]').click()
        # Multi-selection also opens the same editor, pre-checking both members.
        page.locator('[data-select-layer="toggle button/right"]').click()
        page.locator('[data-scene-row="toggle button/right"]').click(button='right')
        page.get_by_role('menuitem', name='排他トグル設定').click()
        expect(member('left')).to_be_checked()
        expect(member('right')).to_be_checked()
        expect(member('third')).not_to_be_checked()
        dialog.locator('#scene-toggle-group').fill('tabs')
        dialog.locator('#scene-toggle-initial').select_option('right')
        apply()
        grouped = read()
        items = grouped['assets']['ui']['toggle button']
        assert items['left']['group'] == items['right']['group'] == 'tabs'
        assert items['left']['default'] == 'off' and items['right']['default'] == 'on'
        assert 'group' not in items['third']
        assert not validate_scene(grouped)
        # Verify that switching to the left withdraws right's ON, including events.
        page.wait_for_function("""() => SceneStudio.previewState().visible.includes('ui.image.under')""")
        page.mouse.click(*canvas_xy(page, -250, 0))
        page.wait_for_function("""() => !SceneStudio.previewState().visible.includes('ui.image.under')""")
        assert page.evaluate("SceneStudio.previewState().toggles['toggle button/right']") is False
        page.mouse.click(*canvas_xy(page, -250, 0))
        assert page.evaluate("SceneStudio.previewState().toggles['toggle button/left']") is True

        # Add the third existing toggle to the existing group.
        pick('third')
        open_settings()
        dialog.locator('#scene-toggle-destination').select_option('tabs')
        for name in ('left', 'right', 'third'):
            expect(member(name)).to_be_checked()
        dialog.locator('#scene-toggle-initial').select_option('third')
        apply()
        expanded = read()
        assert not validate_scene(expanded)
        assert expanded['assets']['ui']['toggle button']['third']['default'] == 'on'
        page.locator('[data-action=doc-undo]').click()
        assert read() == grouped
        page.locator('[data-action=doc-redo]').click()
        assert read() == expanded

        # Detach two members; the remaining singleton is made independent as well.
        pick('third')
        open_settings()
        dialog.locator('#scene-toggle-mode').select_option('independent')
        expect(member('third')).to_be_checked()
        expect(member('left')).not_to_be_checked()
        member('right').check()
        apply()
        final = read()
        assert not validate_scene(final)
        assert all('group' not in item for item in final['assets']['ui']['toggle button'].values())
        # Every non-group setting remains unchanged.
        def without_groups(data):
            data = deepcopy(data)
            for item in data['assets']['ui']['toggle button'].values():
                item.pop('group', None)
                item.pop('default', None)
            return data
        assert without_groups(final) == without_groups(original)
        page.locator('[data-action=doc-save]').click()
        expect(page.locator('#scene-save-status')).to_have_text('保存済み')
        assert json.loads(target.read_text(encoding='utf-8')) == final
        assert not errors, errors
        assert not requests, requests
    finally:
        browser.close()
        pw.stop()
        native._close()
