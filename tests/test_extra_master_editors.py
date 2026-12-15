"""Acceptance tests for source-CSV master editors.

Source contracts:
 design/game/skill_master_csv.md
 design/game/ability_master_csv.md
 design/game/tactics_editor_csv_codes.md (confirmed editor CSV)
"""
from __future__ import annotations

from browser_support import chromium_path

import csv
import io
import shutil
from pathlib import Path

import pytest

from server.extra_masters import (SKILL_COLUMNS, ABILITY_COLUMNS, TACTICS_COLUMNS,
                                  csv_bytes, parse_csv, inspect, metadata, validate_rows, DEFAULTS)
from server.master_paths import OFFLINE_ITEM_KIND, OFFLINE_ITEM_PATH
from server.extra_master_schema import SKILL_MAIN_EFFECTS, SKILL_SUB_EFFECTS, ABILITY_EFFECTS, ABILITY_CONDITIONS
from server.native_bridge import NativeBridge
from server.native_html import build_html


VALID = {
 'offline_item': ['5', '回復,薬', '\n説明\n引用符「\"」'],
 'skill': ['11', '範囲,攻撃', '1行目\n2行目', 'RND_3', 'SELF_BUFF_ATK+FRIEND_CANCEL_ABNORMAL', '1', '7', '5'],
 'ability': ['21', '集中攻撃', '説明', 'SELF_BUFF_ATK', 'ALWAYS', '1', ''],
 'tactics': ['31', '戦術', '説明', '4', 'PARTY_ALL', 'Time', '5', 'BUFF_ATK', '5', '0'],
}


def request(bridge, endpoint, **kwargs):
 response = bridge.request('/api/master-csv/'+endpoint, kwargs)
 assert response['ok'], response
 return response['data']


@pytest.fixture
def service(tmp_path: Path):
 (tmp_path/'assets/data').mkdir(parents=True)
 bridge = NativeBridge(tmp_path)
 yield bridge, tmp_path
 bridge._close()


@pytest.mark.unit
def test_static_codes_are_complete_and_schema_is_explicit():
 assert len(SKILL_MAIN_EFFECTS) == 92
 assert len(SKILL_SUB_EFFECTS) == 12
 assert len(ABILITY_EFFECTS) == 39
 assert len(ABILITY_CONDITIONS) == 15
 assert all('UNKNOWN' not in codes for codes in (SKILL_MAIN_EFFECTS, SKILL_SUB_EFFECTS, ABILITY_EFFECTS, ABILITY_CONDITIONS))
 assert len(SKILL_COLUMNS) == 8 and len(ABILITY_COLUMNS) == 7 and len(TACTICS_COLUMNS) == 10
 assert metadata('tactics')['schema_status'] == 'confirmed_editor'
 assert not any(metadata(k)['runtime_ready'] for k in VALID)


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.parametrize('kind', list(VALID))
def test_csv_roundtrip_keeps_text_and_columns(kind):
 rows = [VALID[kind]]
 data = csv_bytes(kind, rows)
 assert data.decode('utf-8').splitlines()[0] == ','.join(metadata(kind)['columns'])
 assert parse_csv(kind, data) == rows
 assert inspect(kind, rows)['count'] == 1
 assert parse_csv(kind, b'\xef\xbb\xbf'+data) == rows


@pytest.mark.integration
@pytest.mark.parametrize('kind', list(VALID))
def test_edit_save_reload_and_backup_preserves_source(kind, service):
 bridge, root = service
 rel = DEFAULTS[kind]
 initial = request(bridge, 'save', kind=kind, path=rel, rows=[VALID[kind]], expected_sha256=None)
 doc = request(bridge, 'open', kind=kind, path=rel)
 assert doc['rows'] == [VALID[kind]]
 modified = [list(VALID[kind])]
 modified[0][1] = '修正名,\n改行'
 result = request(bridge, 'save', kind=kind, path=rel, rows=modified, expected_sha256=doc['sha256'])
 assert result['backup'] and (root/result['backup']).read_bytes() == csv_bytes(kind, [VALID[kind]])
 assert request(bridge, 'open', kind=kind, path=rel)['rows'] == modified
 assert not bridge.request('/api/master-csv/save', dict(kind=kind, path=rel, rows=modified, expected_sha256=initial['sha256']))['ok']
 assert parse_csv(kind, (root/rel).read_bytes()) == modified


@pytest.mark.integration
@pytest.mark.parametrize('kind', list(VALID))
def test_reject_invalid_path_and_stale_content(kind, service):
 bridge, root = service
 rel = DEFAULTS[kind]
 response = request(bridge, 'save', kind=kind, path=rel, rows=[VALID[kind]], expected_sha256=None)
 file = root/rel
 file.write_bytes(csv_bytes(kind, [[*VALID[kind][:1], 'external', *VALID[kind][2:]]]))
 data = file.read_bytes()
 assert not bridge.request('/api/master-csv/save', dict(kind=kind,path=rel,rows=[VALID[kind]],expected_sha256=response['sha256']))['ok']
 assert file.read_bytes()==data
 for path in ('../escape.csv','assets/data/../../outside.csv', 'assets/sneaky.csv','/tmp/bad.csv'):
  assert not bridge.request('/api/master-csv/save', dict(kind=kind,path=path,rows=[VALID[kind]],expected_sha256=None))['ok']


@pytest.mark.unit
@pytest.mark.parametrize('kind', list(VALID))
def test_invalid_id_and_duplicate_id_block_save(kind):
 for bad in ('0', '00', '-1', '1.2', '１', 'abc', '') + (() if kind == OFFLINE_ITEM_KIND else ('4294967295',)):
  with pytest.raises(ValueError):
   validate_rows(kind, [[bad, *VALID[kind][1:]]])
 with pytest.raises(ValueError, match='重複'):
  validate_rows(kind, [VALID[kind], VALID[kind]])
 if kind == 'tactics':
  with pytest.raises(ValueError):
   validate_rows(kind, [['65536',*VALID[kind][1:]]])
 if kind == OFFLINE_ITEM_KIND:
  with pytest.raises(ValueError, match='先頭ゼロ'):
   validate_rows(kind, [['05', *VALID[kind][1:]]])
  with pytest.raises(ValueError, match='4294967295'):
   validate_rows(kind, [['4294967296', *VALID[kind][1:]]])
  for ident, name in [('1','聖王石'),('2','ゴールド'),('3','騎士ポイント'),('4','騎士メダル')]:
   assert validate_rows(kind, [[ident, name, '']])['count'] == 1
   with pytest.raises(ValueError, match='正式名称'):
    validate_rows(kind, [[ident, '誤名称', '']])
  assert validate_rows(kind, [['4294967295', *VALID[kind][1:]]])['count'] == 1


@pytest.mark.unit
@pytest.mark.parametrize('wrong_index,wrong', [
 (3, 'UNKNOWN'), (3, 'UNSUPPORTED'), (4, 'NOPE'),
 (5, '9'), (5, '-1'), (6, '9'), (7, '6'), (7, '0.5'), (5, ''),
])
def test_skill_invalid_codes_and_levels_rejected(wrong_index, wrong):
 row = list(VALID['skill'])
 row[wrong_index] = wrong
 with pytest.raises(ValueError):
  validate_rows('skill', [row])


@pytest.mark.unit
def test_skill_revive_1based_range_and_zero_unparsed():
 for main,sub,level,extra,prob in (
  ('RND_6','ENEMY_RANDOM_STATUS_INFLICT','6','0','0'),
  ('RND_1_2','ENEMY_STATUS_INFLICT','4','0','0'),
  ('SELF_BUFF_MAX_HP','','8','0','0'),
  ('SELF_NULLIFY_RECEIVED_DAMAGE','','0','0','0'),
  ('FLAT_ENEMY_ONE_ATTACK','SELF_DAMAGE','8','8','0')):
  row = ['12','','',main,sub,level,extra,prob]
  assert validate_rows('skill',[row])['rows'] == [row]
 row = ['12', '復活', '', 'FRIEND_ONE_REVIVE', '', '1', '0', '0']
 assert validate_rows('skill', [row])['rows'] == [row]
 row[5] = '3'
 assert validate_rows('skill', [row])['rows'] == [row]
 row[5] = '4'
 assert validate_rows('skill', [row])['rows'] == [row]
 row[5] = '5'
 with pytest.raises(ValueError):validate_rows('skill', [row])
 row[5] = '0'
 with pytest.raises(ValueError, match='有効段階'): validate_rows('skill', [row])
 for main in ('ENEMY_ONE_ATTACK', 'FLAT_ENEMY_ONE_ATTACK'):
  attack = ['12', '', '', main, 'DAMAGE_X2', '1', '0', '5']
  assert validate_rows('skill', [attack])['rows'] == [attack]
  attack[4] = 'DAMAGE_X2+DAMAGE_X2'
  with pytest.raises(ValueError, match='DAMAGE_X2'): validate_rows('skill', [attack])
 for main in ('ALL_FRIEND_HEAL_HP', 'FRIEND_ONE_REVIVE', 'SELF_BUFF_ATK'):
  with pytest.raises(ValueError, match='DAMAGE_X2'):
   validate_rows('skill', [['12', '', '', main, 'DAMAGE_X2', '1', '0', '5']])


@pytest.mark.unit
@pytest.mark.parametrize('index,value', [(3,'UNKNOWN'),(4,'UNKNOWN'),(3,'NOPE'),(4,'NOPE'),(5,'-1'),(5,'8'),(5,''),(6,'00'),(6,'4'),(6,' '), (6,'-1')])
def test_ability_unknown_classification_and_bad_attribute_rejected(index,value):
 row = list(VALID['ability'])
 row[index] = value
 with pytest.raises(ValueError):validate_rows('ability',[row])


@pytest.mark.unit
def test_ability_attribute_blank_and_zero_and_no_runtime_promise():
 for attr in ('','0','1','2','3'):
  row=list(VALID['ability']);row[6]=attr
  assert validate_rows('ability',[row])['rows'][0][6] == attr
 for effect in ('SELF_EVADE','SELF_COUNTER','SELF_EVADE_COUNTER'):
  row=list(VALID['ability']);row[3:6]=[effect,'ON_ENEMY_ATTACK','1']
  assert validate_rows('ability',[row])['rows']==[row]
  for condition,level in (('ON_INCOMING_DAMAGE','1'),('ALWAYS','1'),('ON_ENEMY_ATTACK','0'),('ON_ENEMY_ATTACK','6')):
   row[4:6]=[condition,level]
   with pytest.raises(ValueError):validate_rows('ability',[row])
 assert not inspect('ability', [VALID['ability']])['runtime_ready']
 row=list(VALID['ability']);row[5]=''
 with pytest.raises(ValueError):validate_rows('ability',[row])


@pytest.mark.unit
def test_tactics_confirmed_editor_fields_preserved_not_inferred():
 row=list(VALID['tactics'])
 row[2]='';row[3:] = ['5','SELF|SELF|SELF','Time','5','BLOCK_SURPRISE|BUFF_ATK|EVADE_CHANCE','0|1|1','1']
 result=inspect('tactics',[row])
 assert result['schema_status']=='confirmed_editor' and not result['runtime_ready']
 assert parse_csv('tactics',csv_bytes('tactics',[row]))[0]==row
 assert result['warnings']  # SELF target needs manual verification


@pytest.mark.unit
@pytest.mark.parametrize('kind',list(VALID))
def test_wrong_header_wrong_column_count_and_corrupt_csv_rejected(kind):
 data=csv_bytes(kind,[VALID[kind]])
 with pytest.raises(ValueError):parse_csv(kind,b'X,Y\n1,2\n')
 with pytest.raises(ValueError):parse_csv(kind,data.rsplit(b',',1)[0])
 with pytest.raises(ValueError):parse_csv(kind,data+b'"unterminated')


@pytest.mark.integration
def test_symlink_paths_blocked(service):
 bridge, root=service
 external=root/'external.csv';external.write_bytes(csv_bytes('skill',[VALID['skill']]))
 (root/'assets/data/link.csv').symlink_to(external)
 assert not bridge.request('/api/master-csv/open', {'kind':'skill','path':'assets/data/link.csv'})['ok']
 assert not bridge.request('/api/master-csv/save', dict(kind='skill',path='assets/data/link.csv',rows=[VALID['skill']],expected_sha256=None))['ok']


@pytest.mark.integration
def test_open_malformed_values_allows_repair(service):
 bridge, root=service
 rel='out/data/ability/ability_master.csv'
 data=csv_bytes('ability',[VALID['ability']]).decode().replace('SELF_BUFF_ATK','BAD_VALUE')
 (root/rel).parent.mkdir(parents=True, exist_ok=True)
 (root/rel).write_text(data,encoding='utf-8')
 doc=request(bridge,'open',kind='ability',path=rel)
 assert doc['issues']
 assert doc['rows'][0][3]=='BAD_VALUE'
 doc['rows'][0][3]='SELF_BUFF_ATK'
 request(bridge,'save',kind='ability',path=rel,rows=doc['rows'],expected_sha256=doc['sha256'])
 assert not request(bridge,'open',kind='ability',path=rel)['issues']


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromium missing')
@pytest.mark.parametrize('kind,route', [(kind,kind+'master') for kind in VALID])
def test_browser_edits_and_saves_master(service,kind,route):
 pw=pytest.importorskip('playwright.sync_api')
 from playwright.sync_api import expect
 bridge,root=service
 with pw.sync_playwright() as engine:
  browser=engine.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
  try:
   page=browser.new_page(viewport={'width':1380,'height':900})
   errors=[]
   page.on('pageerror',lambda error:errors.append(str(error)))
   page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
   page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
   page.on('dialog',lambda dialog: dialog.accept())
   page.set_content(build_html(),wait_until='domcontentloaded')
   page.locator(f'[data-route={route}]').click()
   expect(page.locator('#master-csv-path')).to_have_value(DEFAULTS[kind])
   if kind == OFFLINE_ITEM_KIND:
    assert not page.locator('#master-csv-path').is_editable()
    expect(page.locator('[data-action=effect-toggle], [data-action=master-desc-all], [data-action=master-csv-copy-out]')).to_have_count(0)
   page.locator('[data-action=master-csv-add]').click()
   if kind == OFFLINE_ITEM_KIND:
    expect(page.locator('[data-master-col]')).to_have_count(3)
    expect(page.locator('[data-master-col="0"]')).to_have_value('1')
   for index,value in enumerate(VALID[kind]):
    control=page.locator(f'[data-master-col="{index}"]')
    if control.evaluate('(e)=>e.tagName') == 'SELECT':control.select_option(value)
    else:control.fill(value)
   page.locator('[data-action=master-csv-validate]').click()
   page.locator('[data-action=master-csv-save]').click()
   expect(page.locator('#master-csv-status')).to_contain_text('保存済み')
   assert parse_csv(kind,(root/DEFAULTS[kind]).read_bytes()) == [VALID[kind]]
   page.locator('#master-csv-search').fill(VALID[kind][0]);expect(page.locator('#master-csv-list .character-row')).to_have_count(1)
   if kind == OFFLINE_ITEM_KIND:
    page.locator('[data-action=master-csv-open]').click()
    expect(page.locator('[data-master-col="2"]')).to_have_value(VALID[kind][2])
    page.locator('[data-master-col="1"]').fill('更新')
    page.keyboard.press('Control+s')
    expect(page.locator('#master-csv-status')).to_contain_text('保存済み')
    assert parse_csv(kind,(root/DEFAULTS[kind]).read_bytes())[0][1] == '更新'
    page.locator('[data-action=master-csv-delete]').click()
    expect(page.locator('[data-master-index]')).to_have_count(0)
    page.locator('[data-action=master-csv-save]').click()
    expect(page.locator('#master-csv-status')).to_contain_text('保存済み')
    assert parse_csv(kind,(root/DEFAULTS[kind]).read_bytes()) == []
   assert not errors,errors
  finally:browser.close()


@pytest.mark.integration
def test_offline_item_is_fixed_path_and_independent_of_effect_dictionary(service):
 bridge, root = service
 kind = OFFLINE_ITEM_KIND
 row = VALID[kind]
 assert metadata(kind)['columns'] == ('ID', 'Name', 'Description')
 assert metadata(kind)['default_path'] == OFFLINE_ITEM_PATH == 'out/data/item/offline_item_master.csv'
 assert request(bridge, 'files', kind=kind)['files'] == []
 source = root / OFFLINE_ITEM_PATH
 source.parent.mkdir(parents=True)
 other_paths = ('out/data/item/item.csv', 'assets/data/item/offline_item_master.csv',
                'out/data/item/other.csv', 'out/assets/data/item/offline_item_master.csv')
 for relative in other_paths:
  file = root / relative
  file.parent.mkdir(parents=True, exist_ok=True)
  file.write_bytes(csv_bytes(kind, [row]))
  assert not bridge.request('/api/master-csv/open', {'kind':kind, 'path':relative})['ok']
  assert not bridge.request('/api/master-csv/save', {'kind':kind, 'path':relative,
      'rows':[row], 'expected_sha256':None})['ok']
 assert request(bridge, 'files', kind=kind)['files'] == []
 dictionary = root / 'out/config/master_effect_dictionary.json'
 dictionary.parent.mkdir(parents=True)
 dictionary.write_text('invalid JSON', encoding='utf-8')
 source.write_bytes(b'ID,Name,Description\n0,invalid,\n')
 before = source.read_bytes()
 doc = request(bridge, 'open', kind=kind, path=OFFLINE_ITEM_PATH)
 assert 'ID' in doc['issues'][0] and '0' in doc['issues'][0]
 assert not bridge.request('/api/master-csv/save', {'kind':kind, 'path':OFFLINE_ITEM_PATH,
     'rows':doc['rows'], 'expected_sha256':doc['sha256']})['ok']
 assert source.read_bytes() == before
 saved = request(bridge, 'save', kind=kind, path=OFFLINE_ITEM_PATH, rows=[row], expected_sha256=doc['sha256'])
 assert (root/saved['backup']).read_bytes() == before
 assert request(bridge, 'files', kind=kind)['files'] == [{'path':OFFLINE_ITEM_PATH}]
 assert request(bridge, 'open', kind=kind, path=OFFLINE_ITEM_PATH)['rows'] == [row]
 for relative in other_paths:
  assert (root/relative).read_bytes() == csv_bytes(kind,[row])
