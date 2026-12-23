"""Regression tests for the user's two GAS description parsers.

The GAS and current master CSV outputs are both 1-based (0=unparsed).
Port fidelity and direct CSV preservation are checked independently.
"""
from __future__ import annotations

from browser_support import chromium_path

import json
from pathlib import Path
import shutil
import subprocess

import pytest

from server.extra_masters import csv_bytes, metadata, parse_csv, validate_rows
from server.native_bridge import NativeBridge
from server.native_html import build_html

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / 'tests' / 'fixtures' / 'master_description_parser.js'
FIXTURES = {
    'skill': [
        '', '　', '敵単体攻撃[大]', '敵全体攻撃[小]', '敵全体に固定ダメージ[超特大]',
        '敵を毒状態にする[低確率]', '味方全体のHPを回復[特大]', '自身の攻撃力を中上昇',
        '敵全体攻撃[大]与ダメ2倍', 'ランダム2~5連続攻撃[大]', '攻撃をカウンター',
        '斬に強く打に弱い敵単体攻撃[中]', '次の攻撃でダメージが上昇',
        '蘇生[HP高]', '敵を暗闇状態にする[超超高確率]', '説明文未対応',
    ],
    'tactics': [
        '', '　', 'パーティ全体の攻撃力が極大UP(5分間)',
        '迎撃時にパーティ全体の攻・防が大UP(5分間)',
        'バトルで敵を全滅するとBPが極大回復(バトル8回)',
        '騎士団全員のBPを小回復（20）',
        '対戦騎士団の城強度Lvが特大DOWN(3分間)',
        '斬属性の生存ユニットのHPを中確率で全回復',
        'パーティ全体の速度が大UP&ユニット1体をタレント状態にする(5分間)',
        '攻撃力・速度が中UP(3回)', '回避発動[超高確率]',
        'タクティクスを事前に予約できる', '新しい未対応説明文',
    ],
}


def run_js(script: str):
    output = subprocess.run(['node', '-e', script], capture_output=True, text=True, check=True, timeout=20)
    return json.loads(output.stdout)


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.node
@pytest.mark.skipif(not shutil.which('node'), reason='Node.js not installed')
@pytest.mark.parametrize('kind', ['skill', 'tactics'])
def test_exact_gas_classification_parity(kind):
    # Run each original user-uploaded source separately from the tool parser.
    source = ROOT / 'tests' / 'fixtures' / 'gs_source' / (
        'skill_codes_1based.gs' if kind == 'skill' else 'tactic_codes_1based.gs')
    fn = 'SKILL_CODES' if kind == 'skill' else 'TACTIC_PARSE'
    fixtures = json.dumps(FIXTURES[kind], ensure_ascii=False)
    expression = f'JSON.stringify({fn}({fixtures}.map(s=>[s])))'
    # eval in a sandboxed vm context; no network or filesystem access from GAS.
    js = f'''const vm=require('node:vm'),fs=require('node:fs');
    function execute(source,fn){{const ctx=vm.createContext({{}});vm.runInContext(source,ctx);return JSON.parse(vm.runInContext({json.dumps(expression)}.replace({json.dumps(fn)},fn),ctx));}}
    const src=fs.readFileSync({json.dumps(str(source))},'utf8');
    const port=fs.readFileSync({json.dumps(str(SCRIPT))},'utf8');
    console.log(JSON.stringify([execute(src,'{fn}'),execute(port,'MasterDescriptionParser.{fn}')]));'''
    expected, actual = run_js(js)
    assert actual == expected


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.node
@pytest.mark.skipif(not shutil.which('node'), reason='Node.js not installed')
@pytest.mark.parametrize('kind,description,field_results,raw_levels', [
    ('skill', '敵単体攻撃[大]', {3:'ENEMY_ONE_ATTACK',4:'',5:'3',6:'0',7:'0'}, [3,0,0]),
    ('skill', '敵を毒状態にする[低確率]', {3:'ENEMY_STATUS_POISON',5:'0',7:'1'}, [0,0,1]),
    ('skill', '敵全体に固定ダメージ[超特大]', {3:'FLAT_ALL_ENEMY_ATTACK',5:'5'}, [5,0,0]),
    ('tactics', 'パーティ全体の攻撃力が極大UP(5分間)', {4:'PARTY_ALL',5:'Time',6:'5',7:'BUFF_ATK',8:'6',9:'0'}, [6]),
    ('tactics', '迎撃時にパーティ全体の攻・防が大UP(5分間)', {4:'PARTY_ALL',5:'Time',6:'5',7:'ON_DEFENSE_BUFF_ATK_DEF',8:'3',9:'0'}, [3]),
    ('tactics', '斬属性の生存ユニットのHPを中確率で全回復', {4:'ALLY_ALIVE_SLASH',5:'',6:'0',7:'RECOVER_HP_FULL_CHANCE',8:'2',9:'0'}, [2]),
    ('tactics', '回避発動[超高確率]', {4:'SELF',7:'EVADE_CHANCE',8:'4'}, [4]),
])
def test_adapter_emits_correct_valid_csv_values(kind,description,field_results,raw_levels):
    schema=metadata(kind)
    row=['11','name',description, 'ENEMY_ONE_ATTACK','','0','',''] if kind == 'skill' else ['11','name',description,'4','PARTY_ALL','Time','5','BUFF_ATK','0','0']
    js=f'''const vm=require('node:vm'),fs=require('node:fs');const ctx=vm.createContext({{}});
      vm.runInContext(fs.readFileSync({json.dumps(str(SCRIPT))},'utf8'),ctx);
      console.log(vm.runInContext('JSON.stringify(MasterDescriptionParser.analyze('+{json.dumps(json.dumps(kind))}+
      ','+{json.dumps(json.dumps(description,ensure_ascii=False))}+
      ','+{json.dumps(json.dumps(row,ensure_ascii=False))}+
      ','+{json.dumps(json.dumps(schema,ensure_ascii=False))}+'))',ctx));'''
    result=run_js(js)
    assert result['raw'][2:5] == raw_levels if kind == 'skill' else result['raw'][4:5] == raw_levels
    for i,v in field_results.items():assert result['proposed'][i] == v
    if result['safe']:
        validate_rows(kind,[result['proposed']]);assert parse_csv(kind,csv_bytes(kind,[result['proposed']])) == [result['proposed']]


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.node
@pytest.mark.skipif(not shutil.which('node'), reason='Node.js not installed')
def test_unknown_and_blank_never_auto_overwrite():
    schema=metadata('skill')
    cases=['', '説明文未対応']
    js=f'''const vm=require('node:vm'),fs=require('node:fs');const ctx=vm.createContext({{}});
    vm.runInContext(fs.readFileSync({json.dumps(str(SCRIPT))},'utf8'),ctx);
    console.log(vm.runInContext('JSON.stringify('+{json.dumps(json.dumps(cases,ensure_ascii=False))}+
    '.map(s=>MasterDescriptionParser.analyze("skill",s,["1","","", "ENEMY_ONE_ATTACK","","0","",""],'+{json.dumps(json.dumps(schema,ensure_ascii=False))}+')))',ctx));'''
    result=run_js(js)
    assert not result[0]['safe'] and not result[1]['safe']
    assert result[0]['blank']


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromium not installed')
@pytest.mark.parametrize('kind,description,expected', [
    ('skill', '敵単体攻撃[大]', {'3':'ENEMY_ONE_ATTACK','5':'3','6':'0'}),
    ('tactics', 'パーティ全体の攻撃力が極大UP(5分間)',{'4':'PARTY_ALL','5':'Time','6':'5','7':'BUFF_ATK','8':'6'}),
])
def test_browser_description_preview_apply_validate_save_reload(tmp_path,kind,description,expected):
    playwright=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    (tmp_path/'assets/data').mkdir(parents=True)
    bridge=NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as p:
            browser=p.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1365,'height':900})
                errors=[]
                page.on('pageerror',lambda e:errors.append(str(e)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.on('dialog',lambda d:d.accept())
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator(f'[data-route={kind}master]').click()
                expect(page.locator('#master-csv-path')).to_have_value(f'out/assets/data/{kind}/{kind}_master.csv')
                page.locator('[data-action=master-csv-add]').click()
                page.locator('[data-master-col="1"]').fill('テスト')
                page.locator('[data-master-col="2"]').fill(description)
                if kind=='tactics':page.locator('[data-master-col="3"]').fill('4')
                page.locator('[data-action=master-desc-selected]').click()
                expect(page.locator('#master-desc-preview')).to_contain_text('解析対象1件')
                expect(page.locator('#master-desc-preview')).to_contain_text('適用候補1件')
                for key,value in expected.items():
                    expect(page.locator('#master-desc-preview')).to_contain_text(f'{value or "（空欄）"}')
                page.locator('[data-action=master-desc-apply]').click()
                for key,value in expected.items():
                    expect(page.locator(f'[data-master-col="{key}"]')).to_have_value(value)
                expect(page.locator('#master-csv-status')).to_contain_text('未保存')
                page.locator('[data-action=master-csv-validate]').click()
                expect(page.locator('#notification')).to_contain_text('検証成功')
                page.locator('[data-action=master-csv-save]').click()
                expect(page.locator('#master-csv-status')).to_contain_text('保存済み')
                loaded=bridge.request('/api/master-csv/open', {'kind':kind,'path':f'out/assets/data/{kind}/{kind}_master.csv'})
                assert loaded['ok'], loaded
                assert loaded['data']['rows'][0][2]==description
                for key,value in expected.items():assert loaded['data']['rows'][0][int(key)]==value
                assert not errors,errors
            finally:browser.close()
    finally:bridge._close()

@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromium not installed')
def test_bulk_preview_skips_unknown_and_stale_preview_is_discarded(tmp_path):
    playwright=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    bridge=NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as p:
            browser=p.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1365,'height':900})
                errors=[]
                page.on('pageerror',lambda e:errors.append(str(e)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.on('dialog',lambda d:d.accept())
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=skillmaster]').click()
                page.locator('[data-action=master-csv-add]').click()
                page.locator('[data-master-col="2"]').fill('敵単体攻撃[中]')
                page.locator('[data-action=master-csv-add]').click()
                page.locator('[data-master-col="2"]').fill('完全な未対応文言')
                page.locator('[data-action=master-desc-all]').click()
                expect(page.locator('#master-desc-preview')).to_contain_text('解析対象2件')
                expect(page.locator('#master-desc-preview')).to_contain_text('適用候補1件')
                expect(page.locator('#master-desc-preview')).to_contain_text('要確認1件')
                # Editing Description after preview invalidates all pending changes.
                page.locator('[data-master-col="2"]').fill('別の未対応文言')
                expect(page.locator('#master-desc-preview')).to_be_empty()
                page.locator('[data-action=master-desc-all]').click()
                expect(page.locator('#master-desc-preview')).to_contain_text('適用候補1件')
                page.locator('[data-action=master-desc-apply]').click()
                page.locator('[data-master-index="0"]').click()
                expect(page.locator('[data-master-col="3"]')).to_have_value('ENEMY_ONE_ATTACK')
                expect(page.locator('[data-master-col="5"]')).to_have_value('2')
                page.locator('[data-master-index="1"]').click()
                expect(page.locator('[data-master-col="3"]')).to_have_value('')
                expect(page.locator('[data-master-col="2"]')).to_have_value('別の未対応文言')
                assert not (tmp_path/'out/assets/data/skill/skill_master.csv').exists()
                assert not errors,errors
            finally:browser.close()
    finally:bridge._close()


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.node
@pytest.mark.skipif(not shutil.which('node'), reason='Node.js not installed')
def test_tactics_multiple_effects_preserve_position_and_unparsed_level():
    schema=metadata('tactics')
    row=['1','name','攻撃力・速度が中UP(3回)','9','','','','','','0']
    script = (
        "const vm=require('node:vm'),fs=require('node:fs');"
        "const ctx=vm.createContext({});"
        f"vm.runInContext(fs.readFileSync({json.dumps(str(SCRIPT))},'utf8'),ctx);"
        "console.log(vm.runInContext('JSON.stringify(MasterDescriptionParser.analyze(' + "
        f"{json.dumps(json.dumps('tactics'))} + ',' + "
        f"{json.dumps(json.dumps(row[2],ensure_ascii=False))} + ',' + "
        f"{json.dumps(json.dumps(row,ensure_ascii=False))} + ',' + "
        f"{json.dumps(json.dumps(schema,ensure_ascii=False))} + '))',ctx));"
    )
    result=run_js(script)
    assert result['raw'][3]=='BUFF_ATK|BUFF_SPEED'
    assert result['raw'][4]=='2|2'
    assert result['proposed'][7]=='BUFF_ATK|BUFF_SPEED'
    assert result['proposed'][8]=='2|2'
    assert result['proposed'][4]=='SELF|SELF'
    assert result['proposed'][5]=='Count'
    assert result['proposed'][6]=='3'
    assert result['safe']
    validate_rows('tactics',[result['proposed']])
