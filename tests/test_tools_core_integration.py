"""Host integration checks using only synthetic files and the standard test library."""
from __future__ import annotations

import json
import csv
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from server import master_effect_dictionary as dictionary
from server import quest_random_presets as presets
from server import formation_csv
from server import gacha_tables, quest_index, tools_core


class EffectDictionaryIntegration(unittest.TestCase):
    def test_save_load_extensions_and_conflict(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            rule = {
                'phrase': '新規効果[{power}]',
                'values': {'Effect': 'NEW_EFFECT', 'Condition': 'ALWAYS', 'EffectLevel': '{power}'},
                'level_kind': 'strength',
            }
            self.assertEqual(dictionary.inspect(root, 'ability')['rules'], [])
            saved = dictionary.save(root, 'ability', [rule], None)
            original = (root / dictionary.FILE).read_bytes()
            self.assertEqual(dictionary.inspect(root, 'ability')['rules'], [rule])
            self.assertIn('NEW_EFFECT', dictionary.extensions(root, 'ability')['codes']['Effect'])
            with self.assertRaisesRegex(ValueError, '更新'):
                dictionary.save(root, 'ability', [], None)
            with self.assertRaisesRegex(ValueError, '重複'):
                dictionary.save(root, 'ability', [rule, rule], saved['sha256'])
            self.assertEqual((root / dictionary.FILE).read_bytes(), original)
            updated = dictionary.save(root, 'ability', [], saved['sha256'])
            self.assertEqual((root / updated['backup']).read_bytes(), original)
            self.assertEqual(dictionary.inspect(root, 'ability')['rules'], [])
            self.assertEqual(json.loads(original)['rules']['ability'], [rule])


class QuestPresetIntegration(unittest.TestCase):
    def test_add_update_delete_and_conflict(self):
        fixture = Path(__file__).resolve().parents[1] / 'rust_core/tests/fixtures/phase2b_baseline.json'
        request = json.loads(fixture.read_text(encoding='utf-8'))['presets']['request']
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.assertEqual(presets.load(root), {'presets': [], 'sha256': None})
            saved = presets.change(root, request)
            self.assertEqual(presets.load(root)['presets'], saved['presets'])
            original = (root / presets.FILE).read_bytes()
            with self.assertRaisesRegex(ValueError, '変更'):
                presets.change(root, request)
            invalid = {**request, 'name': 'invalid', 'expected_sha256': saved['sha256'],
                       'conditions': {**request['conditions'], 'item_master_path': 'out/../outside.csv'}}
            with self.assertRaises(ValueError):
                presets.change(root, invalid)
            self.assertEqual((root / presets.FILE).read_bytes(), original)
            updated = presets.change(root, {**request, 'action': 'update', 'new_name': '更新',
                                             'expected_sha256': saved['sha256']})
            self.assertEqual(updated['presets'][0]['name'], '更新')
            self.assertEqual((root / updated['backup']).read_bytes(), original)
            removed = presets.change(root, {'action': 'delete', 'name': '更新',
                                              'expected_sha256': updated['sha256']})
            self.assertEqual(removed['presets'], [])


class FormationIntegration(unittest.TestCase):
    def test_editor_and_public_csv_use_the_same_core(self):
        fixture = Path(__file__).resolve().parents[1] / 'rust_core/tests/fixtures/python_baseline.json'
        sample = json.loads(fixture.read_text(encoding='utf-8'))['formation']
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
            original_atomic = quest_index._atomic_bytes
            calls = 0

            def fail_once(path, content):
                nonlocal calls
                calls += 1
                if calls == 2:
                    raise OSError('synthetic failure')
                return original_atomic(path, content)

            with patch.object(quest_index, '_atomic_bytes', side_effect=fail_once):
                with self.assertRaises(OSError):
                    quest_index.reorder_quests(root, ordered_paths=order, revision=index['revision'])
            self.assertEqual((folder / '10.json').read_bytes(), first)
            self.assertEqual((folder / '42.json').read_bytes(), second)
            self.assertTrue(draft_path.exists())
            self.assertFalse((folder / '1.json').exists())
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
                    writer.writerow([identifier, 0, 0, 100, 10, 10, 0, 0, 0, 0, 0, 0, 0, 0])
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


if __name__ == '__main__':
    unittest.main()
