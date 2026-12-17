"""Host integration checks using only synthetic files and the standard test library."""
from __future__ import annotations

import json
from pathlib import Path
import tempfile
import unittest

from server import master_effect_dictionary as dictionary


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


if __name__ == '__main__':
    unittest.main()
