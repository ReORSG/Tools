"""Reference-only show events: validation, native save and game-data lookup."""
from __future__ import annotations

from copy import deepcopy
from hashlib import sha256
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
import unittest

from PIL import Image
from server.bridge import validate_scene
from server.native_bridge import NativeBridge
from server.quest_routes import scene_buttons
from server.scene_documents import read_preview_scene
from server.scene_features import validate_interactions


def make_scene(file='./assets/ui.png'):
    source = {'file': file, 'uv': {'u0': 0, 'v0': 0, 'u1': 1, 'v1': 1}}
    toggle = {'state': {'off': source, 'on': source}, 'px': -100, 'py': 0,
              'default': 'on', 'group': 'tabs'}
    left = deepcopy(toggle)
    right = deepcopy(toggle)
    right.update(default='off', px=100)
    return {'scene': 'quest/quest_select', 'version': 2,
            'assets': {'background': {}, 'bgm': {}, 'se': {}, 'animation': {},
                       'ui': {'image': {'panel': dict(source, px=10, py=20)},
                              'button': {'quest': {'state': {'idle': source, 'on push': source}}},
                              'toggle button': {'left': left, 'right': right}, 'window': {}}},
            'asset_order': ['ui.image.panel', 'ui.button.quest',
                            'ui.toggle button.left', 'ui.toggle button.right'],
            'critical': ['ui.image.panel'], 'prefetch': ['ui.button.quest']}


def event(target):
    return {'type': 'show_existing', 'target': target}


class TestExistingAssetEvents(unittest.TestCase):
    def test_shared_target_and_nested_owner_are_valid(self):
        scene = make_scene()
        ui = scene['assets']['ui']
        embedded = deepcopy(ui['toggle button']['left'])
        embedded.pop('group')
        embedded['events'] = [event('ui.image.panel')]
        ui['toggle button']['left']['events'] = [
            event('ui.button.quest'),
            {'type': 'show', 'asset': {'group': 'toggle button', 'name': 'nested',
                                      'layer': 0, 'critical': False, 'prefetch': False, 'data': embedded}},
        ]
        ui['toggle button']['right']['events'] = [event('ui.button.quest')]
        self.assertEqual(validate_scene(scene), [])
        # A reference to a root quest button is not an extra button definition.
        self.assertEqual(scene_buttons(json.dumps(scene).encode()), (['quest'], []))

    def test_invalid_and_duplicate_target_rejected_without_exception(self):
        for invalid in (event('ui.image.missing'), event('ui.toggle button.left'),
                        event('background.main'), event([]), event(None),
                        dict(event('ui.image.panel'), asset={})):
            with self.subTest(invalid=invalid):
                scene = make_scene()
                scene['assets']['ui']['toggle button']['left']['events'] = [invalid]
                self.assertTrue(validate_interactions(scene))
        scene = make_scene()
        scene['assets']['ui']['toggle button']['left']['events'] = [event('ui.image.panel')]*2
        self.assertTrue(validate_interactions(scene))
        scene = make_scene()
        scene['assets']['ui']['button']['quest']['events'] = [event('ui.image.panel')]
        self.assertTrue(validate_interactions(scene))

    def test_invalid_nested_target_rejected(self):
        scene = make_scene()
        left = scene['assets']['ui']['toggle button']['left']
        embedded = deepcopy(left)
        embedded.pop('group')
        embedded['events'] = [event('ui.image.missing')]
        left['events'] = [{'type': 'show', 'asset': {'group': 'toggle button',
                           'name': 'nested', 'data': embedded}}]
        self.assertTrue(validate_interactions(scene))

    def test_native_roundtrip_preserves_normal_asset_settings(self):
        scene = make_scene()
        path = 'out/scene/quest/quest_select.json'
        scene['assets']['ui']['toggle button']['right']['events'] = [
            event('ui.image.panel'), event('ui.button.quest')]
        with TemporaryDirectory() as directory:
            root = Path(directory)
            (root/'assets').mkdir()
            Image.new('RGBA', (8, 8), (220, 10, 10, 255)).save(root/'assets/ui.png')
            bridge = NativeBridge(root)
            try:
                result = bridge.request('/api/document/save', {'tool': 'scene',
                                        'path': path, 'data': scene})
                self.assertTrue(result['ok'], result)
                reopened = bridge.request('/api/document/open', {'tool': 'scene', 'path': path})
                self.assertTrue(reopened['ok'], reopened)
                self.assertEqual(reopened['data']['data'], scene)
                digest = sha256((root/'assets/ui.png').read_bytes()).hexdigest()
                wire = make_scene({'name': 'ui.png', 'sha256': digest})
                wire['assets']['ui']['toggle button']['right']['events'] = [
                    event('ui.image.panel'), event('ui.button.quest')]
                self.assertEqual(json.loads((root/path).read_text(encoding='utf-8')), wire)
                self.assertEqual(read_preview_scene(root, scene['scene'])['data'], scene)
                wire['assets']['ui']['image']['panel']['file'] = './assets/ui.png'
                (root/path).write_text(json.dumps(wire), encoding='utf-8')
                self.assertFalse(bridge.request('/api/document/open', {'tool': 'scene', 'path': path})['ok'])
            finally:
                bridge._close()

    @unittest.skipUnless(shutil.which('node'), 'Node.js not available')
    def test_editor_logic(self):
        script = Path(__file__).with_name('scene_show_existing.test.cjs')
        subprocess.run(['node', '--test', str(script)], check=True, timeout=20)
