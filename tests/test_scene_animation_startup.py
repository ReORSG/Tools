"""Native-quality and cold-start tests for Scene animation preparation."""
from __future__ import annotations

import base64
import io
import json
import math
import os
import plistlib
import shutil
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

try:
    from PIL import Image
except ModuleNotFoundError as error:
    if error.name != 'PIL':
        raise
    Image = None

if Image is not None:
    from server import scene_animation_batch as batch
    from server.scene_render import (
        animation_raster_frames, prepare_animation_raster, render_animation_raster, scene_image,
    )

SOURCE = Path(__file__).parent / 'fixtures' / 'motion'


def motion_asset(root):
    assets = root / 'assets'
    assets.mkdir(parents=True, exist_ok=True)
    for name in ('synthetic.ExportJson', 'synthetic.plist', 'synthetic.png'):
        shutil.copyfile(SOURCE / name, assets / name)
    return {'file': './assets/synthetic.ExportJson', 'key': 'attack_in'}


def decoded(value):
    return Image.open(io.BytesIO(base64.b64decode(value.split(',', 1)[1]))).convert('RGBA')


def image_for_frame(sheet, frame):
    pages = sheet.get('pages', [sheet])
    page = next(p for p in pages if p['start'] <= frame < p['start'] + p['count'])
    index = frame - page['start']
    with decoded(page['image']) as raster:
        x = (index % page['columns']) * page['tile_width']
        y = (index // page['columns']) * page['tile_height']
        return raster.crop((x, y, x + page['tile_width'], y + page['tile_height']))


class SceneNativeBridgeTests(unittest.TestCase):
    def test_scene_atlas_frame_validation_in_xml_and_binary_plists(self):
        from engines.motion.plist import inspect_scene_atlas, load_atlas_document

        for format in (plistlib.FMT_XML, plistlib.FMT_BINARY):
            with self.subTest(format=format):
                frames = {'hero': {'frame': '{1,2,3,4}'}}
                data = io.BytesIO(plistlib.dumps({'frames': frames}, fmt=format))
                atlas = inspect_scene_atlas(data)
                self.assertEqual(atlas.frame_names, ['hero'])
                self.assertEqual(atlas.extent, [4, 6])

                frames['broken'] = {'frame': '{invalid}'}
                encoded = plistlib.dumps({'frames': frames}, fmt=format)
                self.assertEqual(load_atlas_document(io.BytesIO(encoded)).kind, 'atlas')
                with self.assertRaisesRegex(ValueError, 'Invalid Scene atlas frame geometry'):
                    load_atlas_document(io.BytesIO(encoded), runtime=True)

    def test_scene_image_filename_case_folds_but_directory_case_does_not(self):
        from server.paths import scene_preview_material_path

        with TemporaryDirectory() as directory:
            root = Path(directory)
            images = root / 'assets' / 'ui'
            images.mkdir(parents=True)
            (images / 'sprite.png').touch()
            self.assertEqual(scene_preview_material_path(root, 'assets/ui/SPRITE.PNG'),
                             'assets/ui/sprite.png')
            with self.assertRaisesRegex(ValueError, 'Scene material file missing'):
                scene_preview_material_path(root, 'assets/UI/sprite.png')

    def test_scene_hca_lookup_does_not_bypass_decoder_consent(self):
        from server.audio_preview import audio_preview
        from server.paths import checked_path, scene_preview_material_path
        from server.storage import StorageError

        with TemporaryDirectory() as directory:
            root = Path(directory)
            assets = root / 'assets'
            assets.mkdir()
            (assets / 'tone.hca').touch()
            path = scene_preview_material_path(root, 'assets/TONE.HCA')
            source = checked_path(root, 'audio', path, must_exist=True)
            self.assertEqual(source.name, 'tone.hca')
            # The native decoder entry point checks consent before locating an executable.
            with self.assertRaisesRegex(StorageError, '外部デコーダー'):
                audio_preview(root, path, source)


@unittest.skipIf(Image is None, 'Pillow is unavailable')
class SceneAnimationTestCase(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.tmp_path = Path(directory.name)
        self.patch_cache_directory()

    def patch_attribute(self, target, attribute, value):
        change = patch.object(target, attribute, value)
        change.start()
        self.addCleanup(change.stop)

    def patch_cache_directory(self):
        # The cache location must not change the profile directory of native child processes.
        self.patch_attribute(batch, '_cache_directory', lambda: self.tmp_path / 'cache')


class SceneAnimationDiagnosticsTests(SceneAnimationTestCase):
    def test_external_atlas_diagnostics_check_texture_extent(self):
        self._check_atlas_diagnostics(embedded=False)

    def test_embedded_atlas_diagnostics_check_texture_extent(self):
        self._check_atlas_diagnostics(embedded=True)

    def _check_atlas_diagnostics(self, *, embedded):
        tmp_path = self.tmp_path
        from server import scene_load_diagnostics, scene_logic

        resource_findings = scene_load_diagnostics.resource_findings

        assets = tmp_path / 'assets'
        assets.mkdir()
        scene = {
            'version': 2, 'scene': 'home', 'asset_order': ['ui.image.hero'],
            'critical': [], 'prefetch': [],
            'assets': {'background': {}, 'animation': {}, 'bgm': {}, 'se': {}, 'ui': {
                'image': {'hero': {'source': {
                    'type': 'plist_sprite', 'plist': './assets/hero.plist', 'sprite': 'hero',
                }}},
                'button': {}, 'toggle button': {}, 'window': {},
            }},
        }
        atlas = {'frames': {'hero': {'frame': '{0,0,4,4}'}}}
        for width in (3, 4):
            with Image.new('RGBA', (width, 4)) as image:
                if embedded:
                    data = io.BytesIO()
                    image.save(data, format='PNG')
                    atlas['textureImageData'] = data.getvalue()
                else:
                    image.save(assets / 'hero.png')
            (assets / 'hero.plist').write_bytes(plistlib.dumps(atlas))
            plan = {'Ok': scene_logic.call('scene-load-checks', scene)}
            findings, readiness = scene_load_diagnostics.planned_resource_findings(tmp_path, scene, plan)
            self.assertEqual(readiness['critical_ready'], width == 4)
            if width == 3:
                self.assertEqual(len(findings), 1)
                self.assertIn('必要範囲 4×4、画像 3×4', findings[0]['message'])
            else:
                self.assertEqual(findings, [])
        if not embedded:
            # An existing file with the wrong encoding is still unavailable to the game.
            with Image.new('RGB', (4, 4)) as image:
                image.save(assets / 'hero.png', format='JPEG')
            findings = resource_findings(tmp_path, scene)
            self.assertEqual(len(findings), 1)
            self.assertIn('初期表示', findings[0]['message'])
            self.assertIn('画像の形式と拡張子が一致しません。 hero.png', findings[0]['message'])
            with Image.new('RGBA', (4, 4)) as image:
                image.save(assets / 'hero.png')
            scene['assets']['ui']['image']['direct'] = {'file': './assets/hero.png'}
            scene['asset_order'].append('ui.image.direct')
            verified = []
            read_dimensions = scene_load_diagnostics._image_dimensions

            def capture_dimensions(source):
                verified.append(source)
                return read_dimensions(source)

            self.patch_attribute(scene_load_diagnostics, '_image_dimensions', capture_dimensions)
            self.assertEqual(resource_findings(tmp_path, scene), [])
            self.assertEqual(verified, [assets / 'hero.png'])

    def test_scene_image_diagnostics_reject_header_only_jpeg(self):
        tmp_path = self.tmp_path
        from server.scene_load_diagnostics import _image_dimensions

        path = tmp_path / 'truncated.jpg'
        with Image.new('RGB', (128, 128)) as image:
            image.save(path)
        path.write_bytes(path.read_bytes()[:-32])
        with Image.open(path) as image:
            self.assertEqual(image.size, (128, 128))
        with self.assertRaisesRegex(ValueError, '画像ファイルの形式を検証できません。'):
            _image_dimensions(path)

    def test_scene_particle_diagnostics_verify_embedded_image(self):
        tmp_path = self.tmp_path
        from server.scene_load_diagnostics import _resource_check

        plist = tmp_path / 'emitter.plist'
        settings = {'emitterType': 0, 'maxParticles': 1, 'particleLifespan': 1.0}
        settings['textureImageData'] = b'broken image'
        plist.write_bytes(plistlib.dumps(settings))
        self.assertIn('画像ファイルの形式を検証できません。', _resource_check(tmp_path, plist, {}).error)

        data = io.BytesIO()
        with Image.new('RGBA', (4, 4)) as image:
            image.save(data, format='PNG')
        settings['textureImageData'] = data.getvalue()
        plist.write_bytes(plistlib.dumps(settings))
        self.assertIsNone(_resource_check(tmp_path, plist, {}).error)


class SceneRasterTests(SceneAnimationTestCase):
    def assert_vector_close(self, actual, expected):
        self.assertEqual(len(actual), len(expected))
        for value, target in zip(actual, expected):
            self.assertTrue(math.isclose(value, target, rel_tol=1e-6, abs_tol=1e-12),
                            (actual, expected))

    def capture_sampling_filters(self, viewer_core, function):
        draw = getattr(viewer_core, function)
        filters = []

        def capture(*args, **kwargs):
            filters.append(kwargs.get('resample'))
            return draw(*args, **kwargs)

        self.patch_attribute(viewer_core, function, capture)
        return filters

    def test_motion_pose_tracks_interpolated_bones(self):
        from engines.motion.animation import viewer_core

        entry = motion_asset(self.tmp_path)
        prepared = prepare_animation_raster(self.tmp_path, entry)
        frames = animation_raster_frames(prepared, 0, 12)
        self.assertTrue(frames)
        for index in sorted(set(frames)):
            model, movement = prepared['model'], prepared['movement']
            shared = viewer_core._compose_pose_uncached(
                model, movement, index, bone_draws=prepared['bone_draws'][index])
            self.assertEqual([(part.bone_name, part.image_name) for part in shared], [
                ('root', 'synthetic_body'), ('head', 'synthetic_head'),
            ])
            # The fixture interpolates x and skew linearly between frames 0, 9 and 17.
            if index <= 9:
                x, angle = -14 * index / 9, .12 * index / 9
            else:
                progress = (index - 9) / 8
                x, angle = -14 + 4 * progress, .12 * (1 - progress)
            sine, cosine = math.sin(angle), math.cos(angle)
            self.assert_vector_close(shared[0].matrix, (1, 0, 0, 1, x, 0))
            self.assert_vector_close(shared[1].matrix, (cosine, sine, -sine, cosine, x, 34))
            for part in shared:
                self.assertEqual(part.tint, (255, 255, 255, 255))
                self.assertEqual(part.z, 0)
                self.assertEqual(part.blend, (770, 771))

    def test_lossless_sheet_matches_individual_renderer(self):
        tmp_path = self.tmp_path
        from engines.motion.animation import viewer_core

        # The GPU path bypasses the per-sprite CPU hook. Check the filter at both boundaries.
        armature_filters = self.capture_sampling_filters(viewer_core, 'render_armature')
        scene_sampling_filters = self.capture_sampling_filters(viewer_core, '_draw_affine_sprite')

        entry = motion_asset(tmp_path)
        prepared = prepare_animation_raster(tmp_path, entry)
        animation_raster_frames(prepared, 0, 12)
        sheet = batch._raster_sheet(tmp_path, entry, 0, 12)
        for index in range(12):
            frame = scene_image(tmp_path, 'animation', entry, frame=index)
            with decoded(frame['image']) as reference, image_for_frame(sheet, index) as actual:
                reference_size = reference.size
                self.assertEqual(reference_size, actual.size, f'Frame {index}')
                self.assertTrue(reference.tobytes() == actual.tobytes(), f'Frame {index} changed pixels')
        self.assertEqual(sheet['bounds'], frame['bounds'])
        self.assertEqual(set(armature_filters), {Image.Resampling.BILINEAR})
        # Exercise CPU sampling even on a host that rendered every frame on the GPU.
        from server import gpu_preview
        self.patch_attribute(gpu_preview, 'render', lambda *args, **kwargs: None)
        with render_animation_raster(prepared, 0) as cpu_frame:
            self.assertEqual(cpu_frame.size, reference_size)
        self.assertEqual(set(scene_sampling_filters), {Image.Resampling.BILINEAR})

    def test_widget_raster_uses_inherited_pose_and_stepped_visibility(self):
        tmp_path = self.tmp_path
        from engines.motion.animation import viewer_core

        scene_sampling_filters = self.capture_sampling_filters(viewer_core, '_draw_affine_sprite')

        child = {'classname': 'ImageView', 'options': {
            'name': 'sprite', 'texture': 'fixture.png', 'x': 5, 'y': 5, 'width': 4, 'height': 4,
        }}
        root = {'classname': 'Panel', 'options': {
            'x': 10, 'y': 10, 'width': 10, 'height': 10, 'opacity': 128,
        }, 'children': [child]}
        action = viewer_core.UIAction('show', 2, False, 60, {
            'sprite': ({'frameid': 0}, {'frameid': 1, 'visible': False}),
        })
        with Image.new('RGBA', (4, 4), 'white') as sprite:
            model = viewer_core.UIAnimationModel(
                tmp_path / 'widget.ExportJson', 20, 20, root, (action,), {'fixture.png': sprite})
            prepared = {'model': model, 'movement': action, 'is_ui': True,
                        'raster_width': 20, 'raster_height': 20, 'camera': (0, 0)}
            self.assertEqual(animation_raster_frames(prepared, 0, 2), [0, 1])
            index, matrix, alpha = prepared['widget_poses'][0][1]
            self.assertEqual(index, 1)
            self.assert_vector_close(matrix, [1, 0, 0, 1, 0, 0])
            self.assertAlmostEqual(alpha, 128 / 255)
            with render_animation_raster(prepared, 0) as first:
                self.assertTrue(first.getchannel('A').getbbox())
            with render_animation_raster(prepared, 1) as second:
                self.assertIsNone(second.getchannel('A').getbbox())
        self.assertEqual(scene_sampling_filters, [Image.Resampling.BILINEAR])

    def test_widget_rejects_ambiguous_atlas_sprites_and_keeps_unique_images(self):
        tmp_path = self.tmp_path
        from engines.motion.animation import viewer_core

        for page, sprites in [('left', ['shared.png', 'unique.png']), ('right', ['shared.jpg'])]:
            frames = {sprite: {'frame': f'{{{index},0,1,1}}'}
                      for index, sprite in enumerate(sprites)}
            (tmp_path / f'{page}.plist').write_bytes(plistlib.dumps({'frames': frames}))
            with Image.new('RGBA', (len(sprites), 1), 'white') as image:
                image.save(tmp_path / f'{page}.png')
        with Image.new('RGBA', (1, 1), 'red') as loose:
            loose.save(tmp_path / 'shared.png')

        model = viewer_core.parse_ui_export(tmp_path / 'widget.ExportJson', {
            'widgetTree': {'classname': 'Panel'},
            'textures': ['left.plist', 'left.plist', 'right.plist'],
        })
        self.assertEqual(model.ambiguous_atlas_names, {'shared'})
        self.assertIsNone(viewer_core._ui_image(model, {'texture': 'shared.png'}))
        self.assertIsNotNone(viewer_core._ui_image(model, {'texture': 'unique.png'}))
        self.assertNotIn('shared.png', {path.name for path in model.loaded_images})

    def test_armature_scopes_each_display_to_its_authored_atlas(self):
        tmp_path = self.tmp_path
        from engines.motion.animation import viewer_core

        for page, color in [('left', 'red'), ('right', 'blue')]:
            (tmp_path / f'{page}.plist').write_bytes(plistlib.dumps({
                'frames': {'hero.png': {'frame': '{0,0,1,1}'}}
            }))
            with Image.new('RGBA', (1, 1), color) as image:
                image.save(tmp_path / f'{page}.png')
        source = tmp_path / 'scoped.ExportJson'
        source.write_text(json.dumps({
            'armature_data': [{'name': 'unit', 'bone_data': [
                {'name': 'override', 'display_data': [{'name': 'hero.png', 'plist': 'left.plist'}]},
                {'name': 'default', 'display_data': [{'name': 'hero.png'}]},
                {'name': 'missing', 'display_data': [{'name': 'hero.png', 'plist': 'missing.plist'}]},
            ]}],
            'texture_data': [{'name': 'hero.png', 'width': 1, 'height': 1, 'plistFile': 'right.plist'}],
        }), encoding='utf-8')
        model = viewer_core.parse_exportjson(source)
        viewer_core.resolve_armature_images(model, allowed_root=tmp_path)
        self.assertEqual(viewer_core._armature_image(model, 'hero', 'left.plist').getpixel((0, 0)), (255, 0, 0, 255))
        self.assertEqual(viewer_core._armature_image(model, 'hero', 'right.plist').getpixel((0, 0)), (0, 0, 255, 255))
        self.assertIsNone(viewer_core._armature_image(model, 'hero', 'missing.plist'))
        placed = viewer_core.compose_pose(model, model.movements[0], 0)
        by_bone = {sprite.bone_name: sprite.image for sprite in placed}
        self.assertEqual(by_bone['override'].getpixel((0, 0)), (255, 0, 0, 255))
        self.assertEqual(by_bone['default'].getpixel((0, 0)), (0, 0, 255, 255))
        self.assertIsNone(by_bone.get('missing'))


class SceneAnimationCacheTests(SceneAnimationTestCase):
    def motion_sheet(self):
        entry = motion_asset(self.tmp_path)
        source = self.tmp_path / entry['file']
        signature = batch.animation_source_signature(self.tmp_path, source)
        return entry, (str(source), signature, entry['key'], 0, 1)

    def test_animation_dependency_rejects_a_file_changed_during_hashing(self):
        tmp_path = self.tmp_path
        from server import bridge
        from server.storage import StorageError, sha256

        texture = tmp_path / 'texture.png'
        texture.write_bytes(b'initial contents')
        with patch('server.bridge.hash_file', side_effect=StorageError('native hash conflict')):
            with self.assertRaisesRegex(ValueError, 'native hash conflict'):
                bridge.animation_dependency_signature((texture,))
        self.assertEqual(bridge.animation_dependency_signature((texture,))[0][2], sha256(b'initial contents'))

    def test_disk_sheet_identity_uses_content_and_relative_dependency_paths(self):
        tmp_path = self.tmp_path
        from server.bridge import animation_dependency_signature

        def cache_key(folder):
            folder.mkdir()
            source, texture = folder / 'example.ExportJson', folder / 'texture.png'
            source.write_bytes(b'source')
            texture.write_bytes(b'texture')
            signature = animation_dependency_signature((source, folder, texture))
            return (str(source), signature, 'motion', 1, 2), texture

        original, _ = cache_key(tmp_path / 'original')
        relocated, texture = cache_key(tmp_path / 'relocated')
        first = batch._disk_path(original)
        self.assertEqual(batch._disk_path(relocated), first)
        self.assertNotEqual(batch._disk_path((*original[:-2], 2, 2)), first)
        texture.write_bytes(b'changed')
        self.assertEqual(batch._disk_path(relocated), first)
        refreshed = (relocated[0], animation_dependency_signature(
            tuple(Path(name) for name, _, _ in relocated[1])), *relocated[2:])
        self.assertNotEqual(batch._disk_path(refreshed), first)
        self.patch_attribute(batch, 'CACHE_FORMAT_VERSION', batch.CACHE_FORMAT_VERSION - 1)
        self.assertNotEqual(batch._disk_path(original), first)

    def test_disk_cache_reuses_frames_and_invalidates_on_png_change(self):
        tmp_path = self.tmp_path

        entry, key = self.motion_sheet()

        file = tmp_path / entry['file']
        calls = 0
        original = batch._raster_sheet

        def counted(*args):
            nonlocal calls
            calls += 1
            return original(*args)

        self.patch_attribute(batch, '_raster_sheet', counted)
        first = batch._load_or_raster(tmp_path, entry, 0, 1, key)
        second = batch._load_or_raster(tmp_path, entry, 0, 1, key)
        self.assertEqual(calls, 1)
        self.assertEqual(second, first)
        self.assertTrue(batch._disk_path(key).exists())
        texture = tmp_path / 'assets/synthetic.png'
        stamp = texture.stat()
        os.utime(texture, ns=(stamp.st_atime_ns, stamp.st_mtime_ns + 2_000_000_000))
        self.assertEqual(batch.animation_source_signature(tmp_path, file), key[1])
        self.assertEqual(batch._load_or_raster(tmp_path, entry, 0, 1, key), first)
        self.assertEqual(calls, 1)
        Image.new('RGBA', (96, 64), (255, 0, 0, 255)).save(texture)
        changed_key = (str(file), batch.animation_source_signature(tmp_path, file), entry['key'], 0, 1)
        self.assertNotEqual(key, changed_key)
        changed = batch._load_or_raster(tmp_path, entry, 0, 1, changed_key)
        self.assertEqual(calls, 2)
        self.assertNotEqual(changed['image'], first['image'])

    def test_raster_discards_changed_dependencies_even_with_the_same_metadata(self):
        tmp_path = self.tmp_path

        entry, key = self.motion_sheet()
        texture = tmp_path / 'assets/synthetic.png'

        stamp = texture.stat()

        def changed(*_args):
            raw = texture.read_bytes()
            texture.write_bytes(raw[:-1] + bytes([raw[-1] ^ 1]))
            os.utime(texture, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
            return {'image': 'new sheet'}

        self.patch_attribute(batch, '_disk_read', lambda *_args: None)
        self.patch_attribute(batch, '_disk_write', lambda *_args: self.fail('stale sheet persisted'))
        self.patch_attribute(batch, '_raster_sheet', changed)

        self.assertIsNone(batch._load_or_raster(tmp_path, entry, 0, 1, key))

    def test_widget_loose_image_is_in_the_signature_before_rendering(self):
        tmp_path = self.tmp_path
        from server.scene_render import _ui_model

        assets = tmp_path / 'assets'
        source = assets / 'animation' / 'widget.ExportJson'
        sprite = assets / 'textures' / 'sprite.png'
        source.parent.mkdir(parents=True)
        sprite.parent.mkdir()
        source.write_text(json.dumps({
            'designWidth': 20, 'designHeight': 20,
            'widgetTree': {'classname': 'ImageView', 'options': {
                'texture': 'sprite.png', 'width': 4, 'height': 4, 'x': 10, 'y': 10,
            }},
            'animation': {'actionlist': [{'name': 'show'}]},
        }), encoding='utf-8')
        with Image.new('RGBA', (4, 4), 'white') as image:
            image.save(sprite)
        entry = {'file': './assets/animation/widget.ExportJson', 'key': 'show'}
        before = batch.animation_source_signature(tmp_path, source)
        self.assertIn(str(sprite), {path for path, _, _ in before})
        model = _ui_model(source, scene_assets=assets)
        stamp = source.stat()
        os.utime(source, ns=(stamp.st_atime_ns, stamp.st_mtime_ns + 2_000_000_000))
        self.assertIs(_ui_model(source, scene_assets=assets), model)
        prepared = prepare_animation_raster(tmp_path, entry)
        self.assertFalse(prepared['model'].loaded_images)
        self.assertEqual(animation_raster_frames(prepared, 0, 1), [0])
        with render_animation_raster(prepared, 0) as frame:
            self.assertIsNotNone(frame.getbbox())
        self.assertIn(sprite, prepared['model'].loaded_images)
        self.assertEqual(batch.animation_source_signature(tmp_path, source), before)

    def test_disk_cache_evicts_by_age_then_path_and_keeps_exact_limit(self):
        directory = batch._cache_directory()
        directory.mkdir()
        for name, stamp in [('b.json', 2), ('a.json', 2), ('z.json', 1), ('other.tmp', 1)]:
            path = directory / name
            path.write_bytes(b'x')
            os.utime(path, (stamp, stamp))

        sheet = {'start': 0, 'count': 1, 'image': 'data:image/png;base64,AA=='}
        size = len(json.dumps(sheet, separators=(',', ':')).encode())
        with patch.object(batch, 'MAX_DISK_CACHE_BYTES', size + 1):
            batch._disk_write(directory / 'new.json', sheet)
        self.assertEqual({p.name for p in directory.iterdir()}, {'other.tmp', 'b.json', 'new.json'})

    def test_corrupt_disk_cache_is_regenerated(self):
        tmp_path = self.tmp_path
        entry, key = self.motion_sheet()

        path = batch._disk_path(key)
        path.parent.mkdir(parents=True)
        path.write_text('{invalid', encoding='utf-8')
        sheet = batch._load_or_raster(tmp_path, entry, 0, 1, key)
        self.assertTrue(sheet['image'].startswith('data:image/png;base64,'))
        self.assertEqual(batch._disk_read(key), sheet)


class SceneAnimationStartupTests(SceneAnimationTestCase):
    def test_browser_requests_initial_frame_before_larger_sheets(self):
        tmp_path = self.tmp_path
        from browser_support import chromium_path

        if not chromium_path():
            self.skipTest('Chromium unavailable')
        try:
            from playwright.sync_api import sync_playwright
        except ModuleNotFoundError as error:
            if error.name != 'playwright':
                raise
            self.skipTest('Playwright is unavailable')
        from server.native_bridge import NativeBridge
        from server.native_html import build_html
        from support import fixture

        doc = fixture(tmp_path)
        entry = motion_asset(tmp_path)
        doc['assets']['animation'] = {'running': entry}
        doc['asset_order'].append('animation.running')
        (tmp_path / 'out/scene/sample.json').write_text(json.dumps(doc), encoding='utf-8')
        native = NativeBridge(tmp_path)
        requested = []
        try:
            with sync_playwright() as pw:
                browser = pw.chromium.launch(headless=True, executable_path=chromium_path(), args=['--no-sandbox'])
                try:
                    page = browser.new_page(viewport={'width': 1450, 'height': 900})
                    page.expose_binding('native_request', lambda source, path, data=None: (
                        requested.append((path, data)), native.request(path, data))[1])
                    page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                    page.set_content(build_html(), wait_until='domcontentloaded')
                    page.locator('[data-route="scene"]').click()
                    page.locator('[data-file="out/scene/sample.json"]').click()
                    page.wait_for_function('() => SceneStudio.previewState().animationFrame > 3',timeout=5000)
                    clock_frames = page.evaluate('''() => {
                        const bytes = Uint8Array.from(atob(window.__SCENE_PREVIEW_WASM_B64__),
                            char => char.charCodeAt(0));
                        const clock = new WebAssembly.Instance(new WebAssembly.Module(bytes)).exports;
                        clock.preview_seek(100, 0);
                        clock.preview_foreground(150, 0);
                        const hidden = clock.preview_frame(1000);
                        clock.preview_foreground(1050, 1);
                        return [hidden, clock.preview_frame(1100)];
                    }''')
                    self.assertEqual(clock_frames, [3, 6])
                    page.wait_for_function('() => document.querySelector("#scene-render-status")?.textContent === ""', timeout=5000)
                    batches = [data for path, data in requested if path == '/api/scene/animation-sheet' and data]
                    self.assertTrue(batches)
                    self.assertEqual((batches[0]['start'], batches[0]['count']), (0, 1), batches[:2])
                    self.assertTrue(any(b['start'] == 1 and b['count'] == 11 for b in batches), batches[:3])
                finally:
                    browser.close()
        finally:
            native._close()
