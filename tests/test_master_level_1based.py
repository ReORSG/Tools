"""Regression coverage for the updated 1-based master level convention.

GAS / CSV both store 0 for undetected and 1+ for actual ranked values.
The old 0-based CSV has no schema version; opening it must never silently
translate ambiguous zero values, and malformed empty levels require repair.
"""
from __future__ import annotations

from browser_support import chromium_path

import json
from pathlib import Path
import shutil
import subprocess

import pytest

from server.extra_masters import csv_bytes, metadata, parse_csv, open_master, validate_rows
from server.native_bridge import NativeBridge
from server.native_html import build_html

ROOT = Path(__file__).resolve().parents[1]
PARSER = ROOT / 'tests' / 'fixtures' / 'master_description_parser.js'

SKILL = ['1', 'test', '敵単体攻撃[小]', 'ENEMY_ONE_ATTACK', '', '1', '0', '0']
ABILITY = ['2', 'test', 'test', 'SELF_BUFF_ATK', 'ALWAYS', '1', '']
TACTICS = ['3', 'test', 'パーティ全体の攻撃力が小UP(5分間)', '5', 'PARTY_ALL', 'Time', '5', 'BUFF_ATK', '1', '0']


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.parametrize('kind,original,idx,accepted,illegal', [
    ('skill', SKILL, 5, ('1','8'), ('0','','9','-1','１')),
    ('skill', SKILL, 6, ('0','1','8'), ('','9')),
    ('skill', SKILL, 7, ('0','1','5'), ('','6')),
    ('ability', ABILITY, 5, ('1','7'), ('0','','8')),
    ('tactics', TACTICS, 8, ('0','1','7'), ('','8')),
])
def test_rank_boundaries_keep_explicit_zero_and_numeric_level(kind,original,idx,accepted,illegal):
    for value in accepted:
        row=original.copy();row[idx]=value
        assert parse_csv(kind, csv_bytes(kind,[row])) == [row]
    for value in illegal:
        row=original.copy();row[idx]=value
        with pytest.raises(ValueError): validate_rows(kind,[row])


@pytest.mark.unit
@pytest.mark.compatibility
def test_revive_and_chance_have_independent_level_ranges():
    revive=SKILL.copy(); revive[3]='FRIEND_ONE_REVIVE'
    for valid in ('1','4'):
        revive[5]=valid; validate_rows('skill',[revive])
    revive[5]='5'
    with pytest.raises(ValueError): validate_rows('skill',[revive])
    chance=TACTICS.copy();chance[7]='EVADE_CHANCE'
    for valid in ('0','1','5'):
        chance[8]=valid;validate_rows('tactics',[chance])
    chance[8]='6'
    with pytest.raises(ValueError): validate_rows('tactics',[chance])


@pytest.mark.unit
@pytest.mark.compatibility
def test_composite_levels_preserve_each_zero_position_and_control_zero():
    row=TACTICS.copy()
    row[4]='SELF|PARTY_ALL|SELF'
    row[7]='BLOCK_SURPRISE|BUFF_ATK|EVADE_CHANCE'
    row[8]='0|1|0'
    assert parse_csv('tactics',csv_bytes('tactics',[row])) == [row]
    for malformed in ('|1|0','0||0','0|1|','0|1'):
        candidate=row.copy(); candidate[8]=malformed
        with pytest.raises(ValueError): validate_rows('tactics',[candidate])
    row[8]='1|1|0'
    with pytest.raises(ValueError,match='制御系'): validate_rows('tactics',[row])


@pytest.mark.unit
@pytest.mark.compatibility
def test_tactics_empty_effects_have_explicit_zero_level():
    empty=TACTICS.copy();empty[4]='';empty[7]='';empty[8]='0'
    result=validate_rows('tactics',[empty])
    assert result['warnings']
    empty[8]=''
    with pytest.raises(ValueError):validate_rows('tactics',[empty])


@pytest.mark.integration
@pytest.mark.compatibility
def test_old_csv_blank_level_is_not_silently_rewritten_on_load(tmp_path):
    folder=tmp_path/'assets'/'data';folder.mkdir(parents=True)
    for kind, row, col in [('skill',SKILL,6),('ability',ABILITY,5),('tactics',TACTICS,8)]:
        relative=f'assets/data/{kind}_master.csv'
        old=row.copy();old[col]=''
        header=','.join(metadata(kind)['columns'])+'\n'
        # Values in this test are simple, so a literal CSV is enough.
        original=(header+','.join(old)+'\n').encode('utf-8')
        (tmp_path/relative).write_bytes(original)
        opened=open_master(tmp_path,kind,relative)
        assert opened['rows']==[old]
        assert opened['issues']
        assert (tmp_path/relative).read_bytes()==original
        with pytest.raises(ValueError):csv_bytes(kind,[old])


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.node
@pytest.mark.skipif(not shutil.which('node'),reason='Node.js unavailable')
def test_gas_parser_keeps_first_real_level_and_zero_sentinel_in_csv():
    samples={
      'skill': [
        ('敵単体攻撃[小]',{5:'1',6:'0',7:'0'}),
        ('敵単体攻撃[超極大]',{5:'7',6:'0',7:'0'}),
        ('敵単体攻撃[超超極大]',{5:'8',6:'0',7:'0'}),
        ('味方を蘇生[HP特大]',{5:'4',6:'0',7:'0'}),
        ('敵を毒状態にする[低確率]',{5:'0',6:'0',7:'1'}),
      ],
      'tactics': [
        ('パーティ全体の攻撃力が小UP(5分間)',{8:'1'}),
        ('パーティ全体の攻撃力が超極大UP(5分間)',{8:'7'}),
        ('強襲を無効化する',{8:'0'}),
      ],
    }
    # Only compare recognized cases, as UNKNOWN descriptions must not overwrite.
    script=f'''const vm=require('node:vm'),fs=require('node:fs');
      const ctx=vm.createContext({{}});
      vm.runInContext(fs.readFileSync({json.dumps(str(PARSER))},'utf8'),ctx);
      const samples={json.dumps({k:[d for d,_ in v] for k,v in samples.items()},ensure_ascii=False)};
      const schemas={json.dumps({k:metadata(k) for k in samples},ensure_ascii=False)};
      const results={{}};
      for(const kind of Object.keys(samples)){{
        const row = kind==='skill' ? {json.dumps(SKILL)} : {json.dumps(TACTICS)};
        results[kind]=samples[kind].map(desc=>vm.runInContext(
          'MasterDescriptionParser.analyze('+JSON.stringify(kind)+','+JSON.stringify(desc)+','+JSON.stringify(row)+','+JSON.stringify(schemas[kind])+')',ctx));
      }}
      console.log(JSON.stringify(results));'''
    run=subprocess.run(['node','-e',script],capture_output=True,text=True,check=True,timeout=15)
    results=json.loads(run.stdout)
    for kind,expected in samples.items():
      for (description, fields),result in zip(expected,results[kind]):
        for index,value in fields.items(): assert result['proposed'][index]==value, (description,index,result)


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(),reason='Chromium unavailable')
@pytest.mark.parametrize('kind,route,level_column', [('skill','skillmaster',5),('ability','abilitymaster',5),('tactics','tacticsmaster',8)])
def test_new_master_row_uses_zero_without_manual_initialization(tmp_path,kind,route,level_column):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    (tmp_path/'assets/data').mkdir(parents=True)
    bridge=NativeBridge(tmp_path)
    try:
        with pw.sync_playwright() as p:
            browser=p.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page()
                errors=[]
                page.on('pageerror',lambda exc:errors.append(str(exc)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator(f'[data-route={route}]').click()
                page.locator('[data-action=master-csv-add]').click()
                expect(page.locator(f'[data-master-col="{level_column}"]')).to_have_value('0')
                if kind=='skill':
                    expect(page.locator('[data-master-col="6"]')).to_have_value('0')
                    expect(page.locator('[data-master-col="7"]')).to_have_value('0')
                if kind=='tactics':
                    expect(page.locator('[data-master-col="9"]')).to_have_value('0')
                    page.locator('#tactics-target-add').select_option('PARTY_ALL')
                    page.locator('#tactics-effect-add').select_option('BUFF_ATK')
                    page.locator('#tactics-level-add').select_option('1')
                    page.locator('#tactics-effect-append').click()
                    expect(page.locator('[data-master-col="8"]')).to_have_value('1')
                assert not errors,errors
            finally:browser.close()
    finally:bridge._close()
