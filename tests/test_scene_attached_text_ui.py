"""Browser coverage for editing text in the owning asset and persisting the Scene."""
from __future__ import annotations

from copy import deepcopy
import json

from PIL import Image
import pytest

from scene_text_support import find_font, install_font, make_label, make_scene
from support import CHROME, open_browser


@pytest.mark.browser
@pytest.mark.skipif(not CHROME, reason='Chromiumがありません')
def test_asset_text_editor_apply_cancel_draw_and_reject_formal_save(tmp_path):
    from playwright.sync_api import expect

    font = find_font()
    if font is None:
        pytest.skip('使用可能なローカルテストフォントがありません')
    ref = install_font(tmp_path, font)
    Image.new('RGBA', (60, 32), (220, 40, 40, 255)).save(tmp_path/'assets/ui.png')
    label = make_label(ref, text='開始' if font.suffix.lower() == '.ttc' else 'Start',
                       color='#33AA77FF')
    scene = make_scene(label)
    scene['assets']['ui']['image']['panel'].pop('texts')
    path = tmp_path/'out/scene/text_test.json'
    path.parent.mkdir(parents=True)
    path.write_text(json.dumps(scene, ensure_ascii=False), encoding='utf-8')
    native, pw, browser, page, errors, requests = open_browser(tmp_path)
    try:
        page.locator('[data-route=scene]').click()
        page.locator('[data-file="out/scene/text_test.json"]').click()
        page.locator('[data-pick="image/panel"]').click()
        dialog = page.locator('#modal-host .dialog')
        edit = page.locator('[data-action=scene-text-edit]')

        def set_text():
            edit.click()
            expect(dialog).to_be_visible()
            dialog.locator('#scene-text-content').fill(label['text'])
            dialog.locator('#scene-text-x').fill(str(label['offset_x']))
            dialog.locator('#scene-text-y').fill(str(label['offset_y']))
            dialog.locator('#scene-text-size').fill(str(label['font_size']))
            dialog.locator('#scene-text-color').fill(label['color'][:7])
            dialog.locator('#scene-text-alpha').fill('255')
            dialog.locator('[data-open-dir="assets/fonts"]').click()
            dialog.locator('#scene-text-font-file').select_option(ref[2:])
            dialog.locator('#scene-text-use-font').click()
            expect(dialog.locator('#scene-text-font')).to_have_value(ref)

        set_text()
        dialog.locator('[data-action=cancel]').click()
        assert page.evaluate('state.doc.data') == scene
        set_text()
        dialog.locator('[data-action=submit]').click()
        expect(dialog).to_have_count(0)
        expected = deepcopy(scene)
        expected['assets']['ui']['image']['panel']['texts'] = [label]
        assert page.evaluate('state.doc.data') == expected
        expect(edit).to_contain_text('1件')

        # Actual green glyph pixels on the normal preview, before and after moving the parent.
        green_pixels = """([x,y]) => {
            const ctx=document.querySelector('#scene-preview').getContext('2d');
            const pixels=ctx.getImageData(x,y,120,80).data;
            for(let i=0;i<pixels.length;i+=4) {
                if(pixels[i+1]>=140 && pixels[i+1]>pixels[i]+50 &&
                   pixels[i+1]>pixels[i+2]+30) return true;
            }
            return false;
        }"""
        page.wait_for_function(green_pixels, arg=[780,290])
        page.locator('#scene-field-px').fill('400')
        page.locator('#scene-field-px').dispatch_event('change')
        expected['assets']['ui']['image']['panel']['px'] = 400
        assert page.evaluate('state.doc.data') == expected
        page.wait_for_function(green_pixels, arg=[980,290])
        assert not page.evaluate(green_pixels, [780,290])

        page.locator('[data-action=doc-undo]').click()
        assert page.evaluate("state.doc.data.assets.ui.image.panel.px") == 200
        page.locator('[data-action=doc-redo]').click()
        assert page.evaluate('state.doc.data') == expected
        page.locator('[data-action=doc-save]').click()
        expect(page.locator('#notification')).to_contain_text('UI-35')
        assert json.loads(path.read_text(encoding='utf-8')) == scene
        assert not errors, errors
        assert not requests, requests
    finally:
        browser.close()
        pw.stop()
        native._close()
