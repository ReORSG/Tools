"""Host integration checks using only synthetic files and the standard test library."""
from __future__ import annotations

import json
import csv
import io
from pathlib import Path
import tempfile
import unittest

from server import master_effect_dictionary as dictionary
from server import quest_random_presets as presets
from server import formation_csv
from server import character_master, extra_masters, gacha_tables, quest_index, quest_routes, tools_core


FIXTURES = Path(__file__).resolve().parents[1] / 'rust_core/tests/fixtures'


def baseline_section(name, section):
    return json.loads((FIXTURES / f'{name}_baseline.json').read_bytes())[section]


def ability_rule():
    return {
        'phrase': '新規効果[{power}]',
        'values': {'Effect': 'NEW_EFFECT', 'Condition': 'ALWAYS', 'EffectLevel': '{power}'},
        'level_kind': 'strength',
    }


class TemporaryRootTestCase(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)


class EffectDictionaryIntegration(TemporaryRootTestCase):
    def test_saved_rules_extend_ability_codes_and_can_be_cleared(self):
        rule = ability_rule()
        self.assertEqual(dictionary.inspect(self.root, 'ability')['rules'], [])
        saved = dictionary.save(self.root, 'ability', [rule], None)
        self.assertEqual(dictionary.inspect(self.root, 'ability')['rules'], [rule])
        self.assertIn('NEW_EFFECT', dictionary.extensions(self.root, 'ability')['codes']['Effect'])
        self.assertEqual(json.loads((self.root / dictionary.FILE).read_bytes())['rules']['ability'], [rule])
        updated = dictionary.save(self.root, 'ability', [], saved['sha256'])
        self.assertIsNone(updated['backup'])
        self.assertEqual(dictionary.inspect(self.root, 'ability')['rules'], [])

    def test_conflict_and_duplicate_rules_preserve_saved_bytes(self):
        rule = ability_rule()
        saved = dictionary.save(self.root, 'ability', [rule], None)
        path = self.root / dictionary.FILE
        original = path.read_bytes()
        with self.assertRaisesRegex(ValueError, '更新'):
            dictionary.save(self.root, 'ability', [], None)
        self.assertEqual(path.read_bytes(), original)
        with self.assertRaisesRegex(ValueError, '重複'):
            dictionary.save(self.root, 'ability', [rule, rule], saved['sha256'])
        self.assertEqual(path.read_bytes(), original)


class QuestPresetIntegration(TemporaryRootTestCase):
    def setUp(self):
        super().setUp()
        self.request = baseline_section('phase2b', 'presets')['request']

    def test_add_rename_and_delete(self):
        self.assertEqual(presets.load(self.root), {'presets': [], 'sha256': None})
        saved = presets.change(self.root, self.request)
        self.assertEqual(presets.load(self.root)['presets'], saved['presets'])
        updated = presets.change(self.root, {
            **self.request, 'action': 'update', 'new_name': '更新', 'expected_sha256': saved['sha256'],
        })
        self.assertEqual(updated['presets'][0]['name'], '更新')
        self.assertIsNone(updated['backup'])
        removed = presets.change(self.root, {
            'action': 'delete', 'name': '更新', 'expected_sha256': updated['sha256'],
        })
        self.assertEqual(removed['presets'], [])

    def test_conflict_and_invalid_item_path_preserve_saved_bytes(self):
        saved = presets.change(self.root, self.request)
        path = self.root / presets.FILE
        original = path.read_bytes()
        with self.assertRaisesRegex(ValueError, '変更'):
            presets.change(self.root, self.request)
        self.assertEqual(path.read_bytes(), original)
        invalid = {
            **self.request, 'name': 'invalid', 'expected_sha256': saved['sha256'],
            'conditions': {**self.request['conditions'], 'item_master_path': 'out/../outside.csv'},
        }
        with self.assertRaises(ValueError):
            presets.change(self.root, invalid)
        self.assertEqual(path.read_bytes(), original)


class FormationIntegration(unittest.TestCase):
    def test_editor_and_public_csv_use_the_same_core(self):
        sample = baseline_section('python', 'formation')
        self.assertEqual(formation_csv.normalize_studio_csv(sample['input']), sample['expected'].encode('utf-8'))
        rows = list(csv.reader(io.StringIO(sample['input'].lstrip('\ufeff'))))
        rows[1][0] = '42'
        rows[1][1] = '=Test'
        raw = io.StringIO(newline='')
        csv.writer(raw).writerows(rows)
        with self.assertRaisesRegex(ValueError, '連番'):
            formation_csv.normalize_studio_csv(raw.getvalue())
        published = formation_csv.normalize_formation_csv(raw.getvalue(), protect_formulas=False,
                                                           require_sequential_ids=False)
        self.assertEqual(list(csv.reader(io.StringIO(published.decode('utf-8-sig'))))[1][:2], ['42', '=Test'])


class QuestIndexIntegration(unittest.TestCase):
    def test_title_reorder_draft_remap_and_lock(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            folder = root / 'out/quest'
            folder.mkdir(parents=True)
            first, second = b'{"first":1}\n', b'{"second":2}\n'
            (folder / '10.json').write_bytes(first)
            (folder / '42.json').write_bytes(second)
            (folder / 'notes.json').write_text('{}', encoding='utf-8')
            index = quest_index.quest_index(root)
            self.assertEqual([entry['id'] for entry in index['items']], [10, 42])
            self.assertEqual(index['next_id'], 43)
            self.assertEqual(index['unmanaged_files'], ['notes.json'])
            index = quest_index.set_quest_title(root, quest_id=42, title='第二', revision=index['revision'])
            self.assertEqual(index['items'][1]['title'], '第二')
            old = 'out/quest/42.json'
            draft = tools_core.call('draft.create', {'tool': 'quest', 'path': old, 'data': {'edited': True},
                                                   'source_sha256': index['items'][1]['sha256'], 'saved_at': 'synthetic'})
            draft_path = root / 'out' / draft['name']
            draft_path.parent.mkdir(parents=True)
            draft_path.write_text(draft['content'], encoding='utf-8')
            order = [old, 'out/quest/10.json']
            updated = quest_index.reorder_quests(root, ordered_paths=order, revision=index['revision'])
            self.assertEqual((folder / '1.json').read_bytes(), second)
            self.assertEqual((folder / '2.json').read_bytes(), first)
            self.assertEqual(updated['items'][0]['title'], '第二')
            self.assertFalse(draft_path.exists())
            new_path = tools_core.call('draft.name', {'tool': 'quest', 'path': 'out/quest/1.json'})
            self.assertEqual(json.loads((root / 'out' / new_path).read_bytes())['source_path'], 'out/quest/1.json')
            route_path = root / 'out/data/quest/quest_routes.json'
            route_path.parent.mkdir(parents=True)
            route_path.write_text('{"route":1}', encoding='utf-8')
            locked = quest_index.quest_index(root)
            self.assertTrue(locked['reorder_locked'])
            with self.assertRaises(ValueError):
                quest_index.reorder_quests(root, ordered_paths=['out/quest/2.json', 'out/quest/1.json'], revision=locked['revision'])


class GachaIntegration(unittest.TestCase):
    def test_master_validation_and_canonical_table_save(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            relative = 'out/data/character/character_master.csv'
            master_path = root / relative
            master_path.parent.mkdir(parents=True)
            with master_path.open('w', encoding='utf-8', newline='') as stream:
                writer = csv.writer(stream)
                writer.writerow(gacha_tables.CSV_COLUMNS)
                for identifier in range(1001, 1005):
                    writer.writerow([identifier, 0, 1, 100, 10, 10, 0, 0, 0, 0, 0, 0, 0, 0])
                # A zero-BP row remains in the CSV but must not become a draw candidate.
                writer.writerow([1006, 0, 0, 100, 10, 10, 0, 0, 0, 0, 0, 0, 0, 0])
            master = gacha_tables.load_master(root, relative)
            self.assertEqual(master['ids'], [1001, 1002, 1003, 1004])
            self.assertFalse(gacha_tables.read_table(root, 'rare')['exists'])
            table = {'UR': [1004], 'SSR': [1003], 'SR': [1002], 'R': [1001]}
            request = {'kind': 'rare', 'id': 0, 'table': table, 'master_path': relative,
                       'master_sha256': master['sha256'], 'expected_sha256': None}
            saved = gacha_tables.save_table(root, request)
            target = root / saved['path']
            self.assertEqual(target.read_bytes(), b'{"R":[1001],"SR":[1002],"SSR":[1003],"UR":[1004]}')
            self.assertEqual(gacha_tables.read_table(root, 'rare')['table'], table)
            self.assertEqual(saved['summary']['total'], 4)
            with self.assertRaisesRegex(ValueError, '重複'):
                gacha_tables.validate_table({**table, 'UR': [1001]}, set(master['ids']))
            master_path.write_bytes(master_path.read_bytes() + b'1005,0,0,100,10,10,0,0,0,0,0,0,0,0\n')
            with self.assertRaisesRegex(ValueError, '更新されています'):
                gacha_tables.save_table(root, {**request, 'expected_sha256': saved['sha256']})
            target.write_bytes(b'{"R":[],"R":[],"SR":[],"SSR":[],"UR":[]}')
            with self.assertRaisesRegex(ValueError, '重複'):
                gacha_tables.read_table(root, 'rare')


class SourceMasterIntegration(unittest.TestCase):
    def test_all_master_editors_preserve_csv_and_metadata(self):
        examples = {
            'skill': ['11', 'name,skill', 'line\r\nend', 'RND_3', 'SELF_BUFF_ATK', '1', '7', '5', '8'],
            'ability': ['21', 'name', 'description', 'SELF_BUFF_ATK', 'ALWAYS', '1', ''],
            'tactics': ['31', 'name', 'description', '4', 'PARTY_ALL', 'Time', '5', 'BUFF_ATK', '5', '0', '9'],
            'offline_item': ['5', 'name', 'item.png'],
        }
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for kind, row in examples.items():
                with self.subTest(kind=kind):
                    metadata = extra_masters.metadata(kind, root=root)
                    expected = io.StringIO(newline='')
                    csv.writer(expected, lineterminator='\n').writerows([metadata['columns'], row])
                    original = expected.getvalue().encode('utf-8')
                    self.assertEqual(extra_masters.csv_bytes(kind, [row], root=root), original)
                    saved = extra_masters.save_master(root, kind, {'path': metadata['default_path'],
                                                                  'rows': [row], 'expected_sha256': None})
                    self.assertEqual((root / saved['path']).read_bytes(), original)
                    self.assertEqual(extra_masters.open_master(root, kind, saved['path'])['rows'], [row])
                    self.assertEqual(extra_masters.parse_csv(kind, b'\xef\xbb\xbf' + original), [row])
                    with self.assertRaisesRegex(ValueError, '重複'):
                        extra_masters.validate_rows(kind, [row, row], root=root)

    def test_batch_description_uses_current_dictionary(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            row = ['1', 'name', '新規効果[大]', '', 'ALWAYS', '0', '']
            rule = ability_rule()
            saved = dictionary.save(root, 'ability', [rule], None)
            results = extra_masters.analyze_descriptions(root, 'ability', [row, row], saved['sha256'])
            self.assertEqual(len(results), 2)
            self.assertEqual(results[0], results[1])
            self.assertTrue(results[0]['safe'])
            self.assertEqual(results[0]['proposed'][3:6], ['NEW_EFFECT', 'ALWAYS', '3'])
            with self.assertRaisesRegex(ValueError, '更新'):
                extra_masters.analyze_descriptions(root, 'ability', [row], None)


class CharacterMasterIntegration(unittest.TestCase):
    def test_reference_checks_and_repairable_input(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            skill_path = root / extra_masters.DEFAULTS['skill']
            skill_path.parent.mkdir(parents=True)
            skill_path.write_text(','.join(extra_masters.SKILL_COLUMNS) + '\n11,,,ENEMY_ONE_ATTACK,,1,,,8\n', encoding='utf-8')
            tactics_path = root / extra_masters.DEFAULTS['tactics']
            tactics_path.parent.mkdir(parents=True)
            tactics_path.write_text(','.join(extra_masters.TACTICS_COLUMNS) + '\n1,,,1,PARTY_ALL,,0,BUFF_ATK,1,0,9\n', encoding='utf-8')
            row = [1001, 0, 1, 100, 10, 10, 1, 11, 0, 1, 0, 0, 0, 0]
            self.assertTrue(character_master.inspect(root, [row])['valid'])
            relative = character_master.DEFAULT_PATH
            saved = character_master.save_master(root, {'path': relative, 'rows': [row], 'expected_sha256': None})
            self.assertEqual(character_master.open_master(root, relative)['rows'], [row])
            bad = [*row[:7], 99, *row[8:]]
            with self.assertRaisesRegex(ValueError, 'Skill Masterに存在しません'):
                character_master.save_master(root, {'path': relative, 'rows': [bad], 'expected_sha256': saved['sha256']})
            self.assertEqual(character_master.parse_csv((root / relative).read_bytes()), [row])
            broken = (root / relative).read_bytes().replace(b',100,', b',invalid,')
            (root / relative).write_bytes(broken)
            opened = character_master.open_master(root, relative)
            self.assertEqual(opened['rows'][0][3], 'invalid')
            self.assertTrue(opened['issues'])


class QuestRoutesIntegration(unittest.TestCase):
    def test_rust_catalog_import_and_scene_verified_save(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            scene = root / quest_routes.SCENE_PATH
            scene.parent.mkdir(parents=True)
            scene.write_text(json.dumps({'version': 2, 'scene': 'quest/quest_select',
                                         'assets': {'ui': {'button': {'route': {}}}}}), encoding='utf-8')
            folder = root / 'out/quest'
            folder.mkdir(parents=True)
            quest = {'ap_cost': 10, 'clear_rewards': [], 'enemy_status': {'5': {'objecttype': 0, 'animationeffect': 0,
                     'attribute': 0, 'hp': 10, 'attack': 1, 'defense': 1, 'speed': 0, 'skill1': 0,
                     'skill2': 0, 'gold': 0}}, 'wave1': {'placement': {'mode': 'fixed', 'slots': {
                     '1': {'bosstype': 0, 'id': 5, 'multi': [], 'drop': {}}}}}}
            (folder / '1110102.json').write_text(json.dumps(quest), encoding='utf-8')
            catalog = quest_routes.open_editor(root)
            self.assertEqual(catalog['quests'], [{'id': 1110102, 'story': {'kind': 'オルタンシア伝', 'part': 1,
                                                                        'incremental': '111', 'episode': 1, 'section': 2}}])
            rows = quest_routes.import_rows('button_key,quest_id\nroute,1110102\n', 'csv')
            request = {'rows': rows, 'expected_sha256': None, 'scene_sha256': catalog['scene_sha256'], 'confirmed': True}
            saved = quest_routes.save(root, request)
            self.assertEqual((root / saved['path']).read_bytes(), b'{"route":1110102}')
            self.assertEqual(quest_routes.open_editor(root)['rows'], rows)
            with self.assertRaises(ValueError):
                quest_routes.save(root, {**request, 'expected_sha256': saved['sha256'], 'rows': [['missing', 1110102]]})
            self.assertEqual((root / saved['path']).read_bytes(), b'{"route":1110102}')


class QuestGenerationIntegration(unittest.TestCase):
    def test_quest_generation_and_draft_recovery(self):
        from server import quest_random, drafts
        from server.storage import StorageError
        baseline = baseline_section('python', 'quest_random')
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            sprite = root / 'assets/image/character/sprite'
            sprite.mkdir(parents=True)
            for enemy in baseline['enemy_ids']:
                (sprite / f'mini_{enemy}_l.ExportJson').touch()
            item = root / 'out/data/item/offline_item_master.csv'
            item.parent.mkdir(parents=True)
            item.write_bytes(extra_masters.csv_bytes('offline_item', [[str(i), extra_masters.OFFLINE_ITEM_NAMES.get(i, f'Item {i}'), ''] for i in baseline['item_ids']]))
            if any(baseline['config']['ranges'][key] != [0, 0] for key in ('skill1', 'skill2')):
                skill = root / 'out/data/skill/skill_master.csv'
                skill.parent.mkdir(parents=True)
                skill.write_bytes(extra_masters.csv_bytes('skill', [[str(i), '', '', 'ENEMY_ONE_ATTACK', '', '1', '0', '0'] for i in baseline['skill_ids'] if i]))
            config = baseline['config']
            plan = quest_random.preview(root, config)
            self.assertEqual(plan['document'], baseline['expected'][0])
            result = quest_random.create(root, config, plan['revision'], plan['pool_revision'])
            actual = [json.loads((root / path).read_bytes()) for path in result['created']]
            self.assertEqual(actual, baseline['expected'])
            with self.assertRaises(StorageError):
                quest_random.create(root, config, plan['revision'], plan['pool_revision'])
            path = result['created'][0]
            before = (root / path).read_bytes()
            drafts.save_draft(root / 'out', 'quest', path, {'edited': True})
            self.assertEqual(drafts.load_draft(root / 'out', 'quest', path)['data'], {'edited': True})
            self.assertEqual((root / path).read_bytes(), before)
            drafts.delete_draft(root / 'out', 'quest', path)
            self.assertIsNone(drafts.load_draft(root / 'out', 'quest', path))


class MotionLibraryIntegration(unittest.TestCase):
    def test_motion_library_edit_and_approval(self):
        from server import motion_authoring as motion
        project = motion.new_motion_project()
        summary = motion.motion_summary(project)
        sequence = summary['sequence']
        sequence['wait_after_ticks'][0] = 5
        motion.update_motion(project, 'normal_attack', '', sequence, [])
        project = motion.add_preset(project, 'copy', 'normal_attack')
        self.assertEqual(motion.motion_summary(project, 'copy')['sequence']['wait_after_ticks'][0], 5)
        before = json.dumps(project)
        invalid = dict(sequence, id='changed')
        with self.assertRaises(ValueError):
            motion.update_motion(project, 'normal_attack', '', invalid, [])
        self.assertEqual(json.dumps(project), before)
        with self.assertRaises(ValueError):
            motion.export_library(project)
        for key in ('normal_attack', 'special_attack', 'copy'):
            project = motion.edit_project(project, 'approve_library', {'key': key, 'character_id': '', 'note': 'synthetic'})
        exported = motion.export_library(project)
        self.assertEqual(exported['kind'], 'battle_motion_timing_preset_export')
        self.assertEqual(len(exported['source_evidence']['adoption_notes']), 3)


class PublicDataIntegration(TemporaryRootTestCase):
    def setUp(self):
        super().setUp()
        root = self.root
        baseline = baseline_section('phase2b', 'public')
        for relative, content in baseline['input_bytes'].items():
            path = root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(bytes(content))
        for relative, data in [('assets/a/sample.png', b'one'), ('assets/b/sample.png', b'two'), ('assets/a/single.PNG', b'unique')]:
            path = root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        self.expected = baseline['outputs']

    def test_dictionary_groups_duplicate_filenames_by_hash(self):
        from server import asset_dictionary
        from server.storage import sha256

        records, summary = asset_dictionary.collect(self.root)
        self.assertEqual(summary['files'], 3)
        png = records['.png']
        self.assertEqual(png['directories'], ['./assets/a', './assets/b'])
        self.assertEqual(png['files'], {'sample.png': [0, 1], 'single.PNG': [0]})
        self.assertEqual(png['hash_groups'], {
            'sample.png': {sha256(b'one'): [0], sha256(b'two'): [1]},
        })

    def test_public_archive_matches_quest_bytes_and_manifest(self):
        from server import public_data
        from server.storage import sha256
        from zipfile import ZipFile

        root = self.root
        destination = root / 'public.zip'
        count = public_data.export(root, destination, include_quests=True, include_dictionaries=True)
        with ZipFile(destination) as archive:
            outputs = {name: archive.read(name) for name in archive.namelist()}
        self.assertEqual(count, len(outputs))
        self.assertEqual(outputs['quest/1.json'], bytes(self.expected['quest/1.json']))
        for entry in json.loads(outputs[public_data.MANIFEST_NAME])['files']:
            content = outputs[entry['path'].removeprefix('./assets/')]
            self.assertEqual((len(content), sha256(content)), (entry['size_bytes'], entry['sha256']))
        self.assertFalse((root / 'out/dict').exists())


class StoragePlatformIntegration(TemporaryRootTestCase):
    def test_hash_requests_isolate_roots_and_recheck_changed_files_after_errors(self):
        from server.storage import StorageError, hash_file_at, hash_files_at, sha256
        from server.storage_bridge import close_hash_worker

        self.addCleanup(close_hash_worker)
        first = self.root
        second = first / 'another'
        second.mkdir()
        (first / 'sample').write_bytes(b'first')
        (second / 'sample').write_bytes(b'other')
        self.assertEqual(hash_file_at(first, 'sample'), sha256(b'first'))
        with self.assertRaises(StorageError):
            hash_files_at(second, ['sample', 'missing'])
        self.assertEqual(hash_file_at(second, 'sample'), sha256(b'other'))
        (first / 'sample').write_bytes(b'later')
        self.assertEqual(hash_files_at(first, ['sample']), {'sample': sha256(b'later')})
        close_hash_worker()
        self.assertEqual(hash_file_at(first, 'sample'), sha256(b'later'))

    def test_concurrent_writers_allow_only_one_update_per_revision(self):
        from concurrent.futures import ThreadPoolExecutor
        from server.storage import StorageError, atomic_write, read_bytes

        root = self.root
        relative = 'out/data.json'
        original = b'\x00\xff\noriginal'
        revision = atomic_write(root, relative, original)['sha256']

        def save(content):
            try:
                return atomic_write(root, relative, content, expected_hash=revision, overwrite=True)
            except StorageError:
                return None

        with ThreadPoolExecutor(max_workers=2) as executor:
            results = list(executor.map(save, [b'first', b'second']))
        succeeded = [result for result in results if result is not None]
        self.assertEqual(len(succeeded), 1)
        self.assertIsNone(succeeded[0]['backup'])
        self.assertIn(read_bytes(root, relative), (b'first', b'second'))

    def test_reads_enforce_size_and_paths_and_list_only_output_files(self):
        from server.storage import StorageError, atomic_write, list_files, read_bytes

        root = self.root
        relative = 'out/data.json'
        payload = b'\x00\xff\noriginal'
        atomic_write(root, relative, payload)
        with self.assertRaises(StorageError):
            read_bytes(root, relative, 1)
        for invalid in ('../out/data.json', 'out/.git/config', 'out/.tools-storage.lock'):
            with self.subTest(path=invalid), self.assertRaises(StorageError):
                read_bytes(root, invalid)
        self.assertEqual(list_files(root, frozenset({'.json'})), [{'path': relative, 'size': len(payload)}])

    def test_recovery_replaces_without_backup_and_deletes_idempotently(self):
        from server.storage import delete_recovery, read_bytes, replace_recovery

        root = self.root
        recovery = 'out/.development_tool_suite/draft.json'
        replace_recovery(root, recovery, b'one')
        replace_recovery(root, recovery, b'two')
        self.assertEqual(read_bytes(root, recovery), b'two')
        self.assertEqual(list((root / recovery).parent.glob('*.bak')), [])
        delete_recovery(root, recovery)
        delete_recovery(root, recovery)
        self.assertFalse((root / recovery).exists())


if __name__ == '__main__':
    unittest.main()
