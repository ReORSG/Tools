"""Asset text validation, real-font rasterization, persistence and JS geometry."""
from __future__ import annotations

import base64
from copy import deepcopy
from hashlib import sha256
import io
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
import unittest

from PIL import Image

from server.bridge import validate_scene
from server.native_bridge import NativeBridge
from server.scene_text import document_text_errors, document_text_resource_errors, text_raster


from scene_text_support import find_font, make_label, make_scene, install_font


class TestAssetText(unittest.TestCase):
    def test_structural_validation_and_backwards_compatibility(self):
        scene = make_scene(make_label())
        self.assertEqual(validate_scene(scene), [])
        scene['assets']['ui']['image']['panel'].pop('texts')
        self.assertEqual(validate_scene(scene), [])
        for override in ({'text': ''}, {'text': '   '}, {'text': 'a\t'}, {'text': '\ud800'},
                         {'text': 'あ'*2049}, {'text': 'x\n'*32},
                         {'font': './assets/../out/font.ttf'}, {'font': './assets/ui.png'},
                         {'font': 'arial.ttf'}, {'font_size': True}, {'font_size': 512.5},
                         {'font_size': 0}, {'offset_x': float('inf')}, {'offset_y': None},
                         {'color': '#AABBCC'}, {'color': '#AABBCCZZ'}):
            with self.subTest(override=repr(override)):
                self.assertTrue(document_text_errors(make_scene(make_label(**override))))
        scene = make_scene(make_label())
        scene['assets']['ui']['image']['panel']['texts'] = [make_label() for _ in range(33)]
        self.assertTrue(document_text_errors(scene))

    def test_embedded_asset_text_checked(self):
        scene = make_scene(make_label())
        ui = scene['assets']['ui']
        state = {'file': './assets/ui.png'}
        ui['toggle button']['owner'] = {
            'state': {'off': state, 'on': state}, 'default': 'on',
            'events': [{'type': 'show', 'asset': {'group': 'image', 'name': 'child',
                         'data': {'file': './assets/ui.png', 'texts': [make_label(font_size=-1)]}}}]}
        scene['asset_order'].append('ui.toggle button.owner')
        self.assertTrue(document_text_errors(scene))
        ui['toggle button']['owner']['events'][0]['asset']['data']['texts'][0]['font_size'] = 20
        self.assertEqual(document_text_errors(scene), [])

    def test_non_visual_registries_reject_attached_text_even_when_empty(self):
        for group in ('background', 'bgm', 'se'):
            with self.subTest(group=group):
                scene = make_scene(make_label())
                scene['assets'][group] = {'example': {'texts': []}}
                findings = document_text_errors(scene)
                self.assertEqual(len(findings), 1)
                self.assertIn(f'{group}.example.texts', findings[0])

    def test_real_font_preview_and_font_directory(self):
        font = find_font()
        if font is None:
            self.skipTest('使用可能なローカルテストフォントがありません')
        with TemporaryDirectory() as directory:
            root = Path(directory)
            ref = install_font(root, font)
            # Japanese TTC if available; no font data is shipped in the test.
            text = '開始\nクエスト' if font.suffix.lower() == '.ttc' else 'Start\nQuest'
            label = make_label(ref, text=text)
            bridge = NativeBridge(root)
            try:
                listing = bridge.request('/api/scene/folder?directory=assets%2Ffonts&kind=font')
                self.assertTrue(listing['ok'], listing)
                self.assertEqual([item['path'] for item in listing['data']['files']], [ref[2:]])
                result = bridge.request('/api/scene/text', {'label': label})
                self.assertTrue(result['ok'], result)
                data = result['data']
                with Image.open(io.BytesIO(base64.b64decode(data['image'].split(',',1)[1]))) as img:
                    self.assertEqual(img.mode, 'RGBA')
                    self.assertEqual(img.size, (data['width'], data['height']))
                    self.assertIn((51, 170, 119, 204), img.getdata())
                    self.assertIsNotNone(img.getbbox())
                # Moving only the local anchor never changes the glyph raster.
                self.assertEqual(text_raster(root, dict(label, offset_x=0, offset_y=999)), data)
                smaller = text_raster(root, dict(label, font_size=16))
                self.assertLess(smaller['width'], data['width'])
                self.assertFalse(bridge.request('/api/scene/text', {'label': dict(label, font='./assets/../out/ui.ttf')})['ok'])
                self.assertFalse(bridge.request('/api/scene/text', {'label': dict(label, text='W'*2048, font_size=512)})['ok'])
            finally:
                bridge._close()

    def test_native_save_reopen_validation_and_missing_font(self):
        font = find_font()
        if font is None:
            self.skipTest('使用可能なローカルテストフォントがありません')
        with TemporaryDirectory() as directory:
            root = Path(directory)
            ref = install_font(root, font)
            label = make_label(ref)
            scene = make_scene(label)
            Image.new('RGBA', (60, 32), (10, 20, 30, 255)).save(root/'assets/ui.png')
            bridge = NativeBridge(root)
            path = 'out/scene/text_test.json'
            try:
                self.assertEqual(document_text_resource_errors(root, scene), [])
                validated = bridge.request('/api/document/validate', {'tool':'scene', 'data':scene})
                self.assertTrue(validated['ok'] and validated['data']['valid'], validated)
                saved = bridge.request('/api/document/save', {'tool':'scene', 'path':path, 'data':scene})
                self.assertTrue(saved['ok'], saved)
                reopened = bridge.request('/api/document/open', {'tool':'scene', 'path':path})
                self.assertTrue(reopened['ok'], reopened)
                self.assertEqual(reopened['data']['data'], scene)
                self.assertEqual(reopened['data']['findings'], [])
                bad = deepcopy(scene)
                bad['assets']['ui']['image']['panel']['texts'][0]['font'] = './assets/fonts/missing.ttf'
                self.assertTrue(document_text_resource_errors(root, bad))
                invalid = deepcopy(scene)
                invalid['assets']['ui']['image']['panel']['texts'][0]['font_size'] = 0
                refused = bridge.request('/api/document/save', {'tool':'scene', 'path':path, 'data':invalid,
                    'overwrite':True, 'expected_sha256':saved['data']['sha256']})
                self.assertFalse(refused['ok'])
                draft = bridge.request('/api/draft/save', {'tool':'scene', 'path':path, 'data':scene,
                    'source_sha256':saved['data']['sha256']})
                self.assertTrue(draft['ok'], draft)
                recovered = bridge.request('/api/draft?tool=scene&path=out/scene/text_test.json')
                self.assertEqual(recovered['data']['draft']['data'], scene)
                formal = deepcopy(scene)
                formal['assets']['ui']['image']['panel']['file'] = {
                    'name': 'ui.png', 'sha256': sha256((root/'assets/ui.png').read_bytes()).hexdigest(),
                }
                self.assertEqual(json.loads((root/path).read_text(encoding='utf-8')), formal)
            finally:
                bridge._close()

    @unittest.skipUnless(shutil.which('node'), 'Node.js is not available')
    def test_js_geometry(self):
        subprocess.run(['node', '--test', str(Path(__file__).with_name('scene_attached_text.test.cjs'))],
                       check=True, timeout=20)


# Register pytest categories when installed, while retaining standalone unittest.
try:
    import pytest
except ImportError:
    pass
else:
    TestAssetText.test_structural_validation_and_backwards_compatibility = pytest.mark.unit(
        TestAssetText.test_structural_validation_and_backwards_compatibility)
    TestAssetText.test_embedded_asset_text_checked = pytest.mark.unit(TestAssetText.test_embedded_asset_text_checked)
    TestAssetText.test_real_font_preview_and_font_directory = pytest.mark.integration(
        TestAssetText.test_real_font_preview_and_font_directory)
    TestAssetText.test_native_save_reopen_validation_and_missing_font = pytest.mark.integration(
        TestAssetText.test_native_save_reopen_validation_and_missing_font)
    TestAssetText.test_js_geometry = pytest.mark.node(pytest.mark.unit(TestAssetText.test_js_geometry))
