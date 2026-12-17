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


if __name__ == '__main__':
    unittest.main()
