"""Public ZIP contracts with independent synthetic editing workspaces."""
import copy
import csv
import io
import json
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

from engines.quest import quest_core
from server import character_master, extra_masters, formation_csv, public_data, quest_routes, storage
from server.master_paths import default_master_path
from server.native_bridge import NativeBridge
from server.quest_assets import quest_references


QUEST_PATH = 'out/quest/7.json'
DICTIONARIES = {
    f'{extension}/assets_dict.json'
    for extension in ('css', 'exportjson', 'hca', 'html', 'jpg', 'js', 'json',
                      'otf', 'plist', 'png', 'ttc', 'ttf', 'usm')
}


def quest_document(*, with_rewards=False):
    rewards = [
        {'item_id': 1, 'count': 2},
        {'item_id': 2, 'count': 3},
        {'item_id': 1, 'count': 4},
    ]
    enemy = {
        'objecttype': 0, 'animationeffect': 0, 'attribute': 0, 'hp': 10, 'attack': 1,
        'defense': 1, 'speed': 0, 'skill1': 1, 'skill2': 0, 'gold': 0,
    }
    slot = {
        'bosstype': 0, 'id': 5, 'multi': [],
        'drop': {'1': {'probability': 1, 'count': 1}},
    }
    return {
        'clear_rewards': rewards if with_rewards else [],
        'enemy_status': {'5': enemy},
        'wave1': {'placement': {'mode': 'fixed', 'slots': {'1': slot}}},
    }


def published_master(kind):
    return default_master_path(kind).removeprefix('out/').removeprefix('assets/')


def csv_rows(raw):
    return list(csv.reader(io.StringIO(raw.decode('utf-8-sig'), newline='')))


def formation_bytes(data):
    buffer = io.StringIO(newline='')
    writer = csv.writer(buffer, lineterminator='\r\n')
    writer.writerow(formation_csv.HEADERS)
    writer.writerows(data)
    return buffer.getvalue().encode('utf-8-sig')


class TestPublicExport(unittest.TestCase):
    def put(self, path, data):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        return target

    @classmethod
    def setUpClass(cls):
        rows = {
            'skill': [['1',' 技,名 ', '引用符「\"」\n改行\r単独CR\r\nCRLF', 'ENEMY_ONE_ATTACK','','1','0','0','42'],
                      ['2','','','ENEMY_ONE_ATTACK','','1','0','0','42']],
            'ability': [['1','能力名','攻撃と無関係の表示文,\n\"文字列\"','SELF_BUFF_ATK','ALWAYS','1',''],
                        ['2','','','SELF_BUFF_ATK','ALWAYS','1','']],
            'tactics': [['1','作戦名','説明\n<表示専用>','100','PARTY_ALL','','0','BUFF_ATK','1','0','42'],
                        ['2','','','100','PARTY_ALL','','0','BUFF_ATK','1','0','42']],
            'offline_item': [[str(i),name,'item.png'] for i,name in extra_masters.OFFLINE_ITEM_NAMES.items()],
        }
        formation_rows = [
            ['1', "'=陣形", '引用符\"と,改行\r\n本文', '1','BATTLE_ALL_SKILLPOWERDOWN1', *([''] * 8)],
            ['2', '陣形' * 10, '', '1','NONE', *([''] * 8)],
            ['3', '+名称', '説明' * 128, '1','NONE', *([''] * 8)],
        ]
        cls.rows = rows
        cls.formation_rows = formation_rows
        cls.masters = {
            default_master_path(kind): extra_masters.csv_bytes(kind, data)
            for kind, data in rows.items()
        }
        cls.masters[default_master_path('character')] = character_master.csv_bytes([
            [1001, 0, 1, 100, 10, 10, 1, 1, 0, 1, 0, 0, 0, 0]
        ])
        cls.formation_csv = formation_bytes(formation_rows)

    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        for path, data in self.masters.items():
            self.put(path, data)
        self.formation = self.put('out/data/formation/formation.csv', self.formation_csv)

    def bridge(self):
        bridge = NativeBridge(self.root)
        self.addCleanup(bridge._close)
        return bridge

    def check_manifest(self, manifest, read):
        self.assertEqual(manifest['schema_version'], 1)
        entries = {}
        for entry in manifest['files']:
            path = entry['path']
            self.assertNotIn(path, entries)
            raw = read(path.removeprefix('./assets/'))
            self.assertEqual(entry['size_bytes'], len(raw), path)
            self.assertEqual(entry['sha256'], storage.sha256(raw), path)
            entries[path] = entry
        return entries

    def test_formation_export_preserves_cells_and_checks_utf16(self):
        formation = self.formation
        formation_rows = self.formation_rows
        # Studio still prefixes formula-like cells; publishing must not add/remove it.
        source = self.formation_csv.decode('utf-8-sig')
        studio_rows = csv_rows(formation_csv.normalize_formation_csv(source))
        self.assertEqual(studio_rows[1][1], formation_rows[0][1])
        self.assertEqual(studio_rows[3][1], "'" + formation_rows[2][1])
        for field, invalid in ((1, ''), (1, '陣' * 21), (2, '説' * 257), (1, '𠮷' * 11)):
            invalid_rows = copy.deepcopy(formation_rows)
            invalid_rows[0][field] = invalid
            formation.write_bytes(formation_bytes(invalid_rows))
            with self.assertRaisesRegex(ValueError, 'UTF-16'):
                public_data.collect(self.root)
        arbitrary = copy.deepcopy(formation_rows)
        arbitrary[0][0], arbitrary[1][0] = '0', '42'
        formation.write_bytes(formation_bytes(arbitrary))
        actual = public_data.collect(self.root)['data/formation/formation.csv']
        self.assertEqual(csv_rows(actual), [formation_csv.HEADERS, *arbitrary])

    def test_display_fields_require_signed_integers(self):
        # Optional display records accept integer zero, not null.
        for kind, group, ident, fields in (
            ('character', 'characters', '1001', {'animationeffect': -2147483648}),
            ('skill', 'skills', '1', {'voice': 0, 'skillcost': 2147483647}),
        ):
            relative = f'data/{kind}/{kind}_quest_display.json'
            display = self.put('out/'+relative, json.dumps({'schema_version':1, group:{ident:fields}}).encode())
            valid = display.read_bytes()
            self.assertEqual(public_data.collect(self.root)[relative], valid)
            for field in fields:
                for bad in (None, True, '0', 0.0, 2147483648, -2147483649):
                    # Skill values are parsed as u32 before the signed range check.
                    error = 'invalid_display_dictionary'
                    if kind == 'skill' and bad == 2147483648:
                        error = 'invalid_display_record'
                    with self.subTest(kind=kind, field=field, value=bad):
                        record = {**fields, field: bad}
                        display.write_text(json.dumps({'schema_version': 1, group: {ident: record}}))
                        with self.assertRaisesRegex(ValueError, f'^{error}$'):
                            public_data.collect(self.root)
            display.unlink()

    def test_quest_metadata_and_invalid_rewards(self):
        bridge = self.bridge()
        doc = quest_document()
        quest = self.put(QUEST_PATH, quest_core.serialize_quest(doc))
        for bad in (None, 3, True, '0'):
            invalid = copy.deepcopy(doc)
            invalid['enemy_status']['5']['objecttype'] = bad
            with self.assertRaises(quest_core.QuestError):
                quest_core.serialize_quest(invalid)
        self.assertFalse(bridge.request('/api/quest/metadata/open', {'path': QUEST_PATH})['ok'])
        # Initial clear rewards are mandatory even when empty.
        invalid = copy.deepcopy(doc)
        del invalid['clear_rewards']
        quest.write_text(json.dumps(invalid), encoding='utf-8')
        with self.assertRaises(quest_core.QuestError):
            public_data.collect(self.root, include_quests=True)
        for bad in (None, {}, [{'item_id':1,'count':0}], [{'item_id':1,'count':quest_core.MAX_AMOUNT+1}],
                    [{'item_id':True,'count':1}], [{'item_id':1,'count':'1'}], [{'item_id':1,'count':1,'extra':0}]):
            with self.assertRaises(quest_core.QuestError):
                quest_core.serialize_quest(dict(doc, clear_rewards=bad))
        quest.write_bytes(quest_core.serialize_quest(dict(doc,clear_rewards=[{'item_id':99,'count':1}])))
        with self.assertRaisesRegex(ValueError, 'Offline Item ID'):
            public_data.collect(self.root, include_quests=True)
        invalid = dict(doc,clear_rewards=[{'item_id':1,'count':quest_core.MAX_AMOUNT-4},{'item_id':1,'count':1}])
        with self.assertRaisesRegex(quest_core.QuestError, '報酬上界'):
            quest_core.serialize_quest(invalid)

    def test_zip_preserves_sources_and_display_text(self):
        rows = self.rows
        formation_rows = self.formation_rows
        bridge = self.bridge()
        # No calculation sidecar is required by the current Skill CSV contract.
        self.assertNotIn('data/skill/skill_quest_logic.json', public_data.collect(self.root))
        logic = self.put('out/assets/data/skill/skill_quest_logic.json', b'obsolete original')
        self.assertNotIn('data/skill/skill_quest_logic.json', public_data.collect(self.root))
        original = {p:p.read_bytes() for p in self.root.rglob('*.csv')}
        original[logic] = logic.read_bytes()
        doc = quest_document(with_rewards=True)
        quest = self.put(QUEST_PATH, quest_core.serialize_quest(doc))
        options = {'filename': 'test.zip', 'include_quests': True, 'include_gacha': False}
        out = bridge.request('/api/public-data/export', options)
        self.assertTrue(out['ok'], out)
        with ZipFile(self.root / out['data']['path']) as archive:
            expected_files = {
                p.relative_to(self.root / 'out').as_posix().removeprefix('assets/')
                for p in original if p != logic
            }
            expected_files.add('quest/7.json')
            self.assertCountEqual(archive.namelist(), expected_files | {'game_assets_manifest.json'})
            manifest = json.loads(archive.read('game_assets_manifest.json'))
            entries = self.check_manifest(manifest, archive.read)
            self.assertEqual(list(entries), sorted('./assets/' + name for name in expected_files))
            self.assertEqual({e['kind'] for e in entries.values()}, {
                'character_csv', 'skill_csv', 'ability_csv', 'tactics_csv',
                'offline_item_csv', 'formation_csv', 'quest_json',
            })
            for kind, expected in rows.items():
                raw = archive.read(published_master(kind))
                self.assertFalse(raw.startswith(b'\xef\xbb\xbf'))
                self.assertEqual(extra_masters.parse_csv(kind, raw), expected)
            raw = archive.read('data/formation/formation.csv')
            self.assertTrue(raw.startswith(b'\xef\xbb\xbf') and raw.endswith(b'\r\n'))
            self.assertEqual(csv_rows(raw), [formation_csv.HEADERS, *formation_rows])
            self.assertEqual(
                character_master.parse_csv(archive.read(published_master('character'))),
                [[1001, 0, 1, 100, 10, 10, 1, 1, 0, 1, 0, 0, 0, 0]],
            )
        self.assertTrue(all((p.read_bytes() == data for p, data in original.items())))
        rejected = bridge.request('/api/public-data/export', {**options, 'rewards': None})
        self.assertFalse(rejected['ok'])
        doc['enemy_status']['5']['skill1'] = 99
        quest.write_bytes(quest_core.serialize_quest(doc))
        with self.assertRaisesRegex(ValueError, 'Skill Master'):
            public_data.collect(self.root, include_quests=True)

    def editing_quest(self):
        doc = quest_document(with_rewards=True)
        # Public-only conversion, including unused status rows; preserve exact authoring bytes.
        editing = copy.deepcopy(doc)
        editing['enemy_status']['5']['skill1'] = '1'
        editing['enemy_status']['5']['skill2'] = '2'
        editing['enemy_status']['6'] = dict(editing['enemy_status']['5'], skill1='0', skill2='2')
        editing['enemy_status']['7'] = dict(editing['enemy_status']['5'], skill1='0', skill2='0')
        editing_raw = quest_core.serialize_quest(editing)
        quest = self.put(QUEST_PATH, editing_raw)
        return doc, editing, quest

    def test_unplaced_enemy_skill_references_are_also_validated(self):
        _, editing, quest = self.editing_quest()
        self.assertFalse(
            [f for f in quest_references(self.root, editing, 7) if f['code'].startswith('SKILL_') and f['severity'] == 'reference_error'],
        )
        for bad in ('01',' 1','1 ','+1','-1','1.0','1e0','１','技,名','4294967295',4294967295,'99',99,True,None,1.5):
            broken = copy.deepcopy(editing)
            broken['enemy_status']['6']['skill1'] = bad
            quest.write_text(json.dumps(broken, ensure_ascii=False), encoding='utf-8')
            with self.assertRaisesRegex(ValueError, r'Quest 7/EnemyID 6/skill1'):
                public_data.collect(self.root, include_quests=True)
        broken = copy.deepcopy(editing)
        broken['enemy_status']['6']['skill1'] = 2
        quest.write_text(json.dumps(broken), encoding='utf-8')
        with self.assertRaisesRegex(ValueError, '重複'):
            public_data.collect(self.root, include_quests=True)
        for field, row_path in (('animationeffect', ('enemy_status','6')), ('bosstype', ('wave1','placement','slots','1'))):
            invalid = copy.deepcopy(editing)
            row = invalid
            for key in row_path:
                row = row[key]
            row[field] = None
            quest.write_text(json.dumps(invalid), encoding='utf-8')
            with self.assertRaises(quest_core.QuestError):
                public_data.collect(self.root, include_quests=True)

    def test_dictionary_and_quest_hashes_describe_the_published_bytes(self):
        doc, editing, quest = self.editing_quest()
        editing_raw = quest.read_bytes()
        obsolete = self.put('out/data/rewards.json', b'{"quest_rewards":{}}')
        # Distinct Quest files own their rewards; obsolete reward files are ignored.
        # Existing byte-preserved originals are not silently reformatted by public export.
        quest8 = self.put('out/quest/8.json', json.dumps(dict(doc,clear_rewards=[]), indent=2).encode('utf-8') + b'\n')
        self.put('assets/image/fixture.PNG', b'fixture dictionary data')
        bundle = public_data.collect(self.root, include_quests=True, include_dictionaries=True)
        self.assertEqual(quest.read_bytes(), editing_raw)
        published = quest_core.parse_json_bytes(bundle['quest/7.json'])
        self.assertEqual(
            [(row['skill1'], row['skill2']) for row in published['enemy_status'].values()],
            [(1, 2), (0, 2), (0, 0)],
        )
        self.assertTrue(
            all((type(row[field]) is int for row in published['enemy_status'].values() for field in ('skill1', 'skill2'))),
        )
        self.assertEqual(published['wave1'], editing['wave1'])
        self.assertEqual(bundle['quest/8.json'], quest8.read_bytes())
        self.assertEqual(published['clear_rewards'], editing['clear_rewards'])
        self.assertNotIn('data/rewards.json', bundle)
        self.assertEqual(obsolete.read_bytes(), b'{"quest_rewards":{}}')
        manifest = json.loads(bundle['game_assets_manifest.json'])
        entries = self.check_manifest(manifest, bundle.__getitem__)
        self.assertIn('./assets/quest/8.json', entries)
        self.assertNotEqual(entries['./assets/quest/7.json']['sha256'], storage.sha256(editing_raw))
        dictionaries = {path for path, entry in entries.items() if entry['kind'] == 'asset_dictionary'}
        self.assertEqual(dictionaries, {'./assets/dict/' + name for name in DICTIONARIES})
        hashes = json.loads(bundle['asset_dictionary_sha256.json'])['files']
        self.assertEqual({e['path'] for e in hashes}, DICTIONARIES)
        for entry in hashes:
            self.assertEqual(entry['sha256'], storage.sha256(bundle['dict/' + entry['path']]))
        dictionary = json.loads(bundle['dict/png/assets_dict.json'])
        self.assertEqual(
            [dictionary['directories'][i] + '/fixture.PNG' for i in dictionary['files']['fixture.PNG']],
            ['./assets/image/fixture.PNG'],
        )
        self.assertFalse(list((self.root / 'out/dict').rglob('*.json')))
        for name, raw in bundle.items():
            if name.endswith('.json') and name != 'quest/8.json':
                self.assertEqual(
                    raw,
                    json.dumps(json.loads(raw), ensure_ascii=False, separators=(',', ':')).encode('utf-8'),
                    name,
                )

    def test_routes_are_separate_from_asset_dictionaries(self):
        self.editing_quest()
        self.put('assets/image/fixture.PNG', b'fixture dictionary data')
        bundle = public_data.collect(self.root, include_quests=True, include_dictionaries=True)
        self.put(quest_routes.SCENE_PATH, b'{"version":2,"scene":"quest/quest_select","assets":{"ui":{"button":{"button_a":{},"button_b":{}}}}}')
        route_file = self.put(quest_routes.ROUTE_PATH, b'{"button_a":7,"button_b":7}')
        routed = public_data.collect(self.root, include_quests=True, include_dictionaries=True)
        route_name = 'data/quest/quest_routes.json'
        self.assertEqual(routed[route_name], route_file.read_bytes())
        manifest = json.loads(routed['game_assets_manifest.json'])
        route_entries = [e for e in manifest['files'] if e['kind'] == 'quest_routes_json']
        self.assertEqual(route_entries, [{
            'path': './assets/' + route_name,
            'kind': 'quest_routes_json',
            'size_bytes': len(routed[route_name]),
            'sha256': storage.sha256(routed[route_name]),
        }])
        self.assertEqual(routed['asset_dictionary_sha256.json'], bundle['asset_dictionary_sha256.json'])
        self.assertNotIn(route_name, public_data.collect(self.root))
        self.assertNotIn('scene/quest/quest_select.json', routed)
        route_file.write_bytes(b'{"button_a":999}')
        with self.assertRaisesRegex(ValueError, 'Quest 999'):
            public_data.collect(self.root, include_quests=True)
        route_file.write_bytes(b'{"missing":7}')
        with self.assertRaisesRegex(ValueError, '同名ボタン'):
            public_data.collect(self.root, include_quests=True)
