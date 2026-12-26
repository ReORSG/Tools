"""Behavioral coverage for the original 1-based Ability GAS description parser.

The original uploaded GAS code is the oracle for classification; the CSV schema
and the browser are tested separately to catch integration regressions.
"""
from __future__ import annotations

from browser_support import chromium_path

import json
from pathlib import Path
import shutil
import subprocess

import pytest

from server.extra_masters import metadata, validate_rows, csv_bytes, parse_csv
from server.native_bridge import NativeBridge
from server.native_html import build_html

ROOT = Path(__file__).resolve().parents[1]
ORIGINAL = ROOT / 'tests/fixtures/gs_source/passive_codes_1based.gs'
PORT = ROOT / 'tests/fixtures/master_description_parser.js'

# One or more real representative phrases for every parser rule, plus level
# boundaries, unknown wording, and normalization cases.
EXAMPLES = [
    '', ' ', '戦闘中、自身の攻撃力が常時上昇[小]',
    '戦闘中、自身の攻撃力・防御力が常時上昇[超極大]',
    '戦闘中、自身の防御力が常時上昇[中]',
    'ピンチ時に自身の攻撃力が上昇[大]',
    'HP最大時に通常攻撃ダメージが増加[大]',
    '戦闘不能の味方が多いほど防御力が上昇[特大]',
    '自身の戦闘不能時、味方1体の攻撃力が上昇[中]',
    '自身の戦闘不能時、敵全体の防御力が低下[中]',
    '敵の防御力を無視した攻撃を行う[低確率]',
    '敵単体に与える攻撃ダメージが2倍になる[高確率]',
    '味方の攻撃に合わせて追加攻撃を行う[超高確率]',
    'ピンチ状態にある敵を優先的に攻撃する[低確率]',
    '防御力が低下している敵を優先的に攻撃する[高確率]',
    '敵の挑発効果を無視し、別の敵を攻撃する[中確率]',
    '敵の回避効果を無効化して攻撃する[超超高確率]',
    '敵の反撃効果を無効化して攻撃する[低確率]',
    '固定ダメージ系スキルの威力が上昇[超特大]',
    '敵からの攻撃を回避する[高確率]',
    '敵からの攻撃に対して反撃する[中確率]',
    '敵からの攻撃を回避し、反撃する[超高確率]',
    '自身の戦闘不能時に反撃する[高確率]',
    'ピンチ状態にある味方をかばう[低確率]',
    'ダメージを自身1体で引き受ける[高確率]',
    '戦闘不能になるダメージを受けた際、HP1で生存する[高確率]',
    '攻撃時に敵へ昏睡状態を付与する[低確率]',
    '攻撃時に敵へ毒状態を付与する[超超高確率]',
    '沈黙状態の付与を回避する[中確率]',
    '暗闇状態の付与を回避する[低確率]',
    '自身の戦闘不能時に味方のHPを回復する[超高確率]',
    '一定時間ごとに自身のHPを回復する[大]',
    '騎士団戦のCB時に自身の攻撃力が上昇[極大]',
    '騎士団戦のCB時に与えるダメージが2倍になる[高確率]',
    'クエストで獲得するエピソードptが増加[特大]',
    'クエストで獲得するゴールドが増加[小]',
    '戦闘中、自身の攻撃力が常時上昇［小］',
    '戦闘中、自身の攻撃力及び防御力が常時上昇［中］',
    '敵からの攻撃を回避する[極大]', # invalid level kind
    '見たことのない説明文[小]',
    '敵からの攻撃を回避する',  # missing level label
]


def evaluate_js(source: Path, expression: str):
    code = (
        "const fs=require('node:fs'),vm=require('node:vm');"
        "const context=vm.createContext({});"
        f"vm.runInContext(fs.readFileSync({json.dumps(str(source))},'utf8'),context);"
        f"console.log(vm.runInContext({json.dumps('JSON.stringify(' + expression + ')')},context));"
    )
    result = subprocess.run(['node', '-e', code], capture_output=True, text=True, timeout=15, check=True)
    return json.loads(result.stdout)


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.node
@pytest.mark.skipif(not shutil.which('node'), reason='Node.js unavailable')
def test_passive_rules_match_original_gas_for_every_rule_and_normalization():
    arg = json.dumps([[x] for x in EXAMPLES], ensure_ascii=False)
    expected = evaluate_js(ORIGINAL, f'PASSIVE_PARSE({arg})')
    actual = evaluate_js(PORT, f'MasterDescriptionParser.PASSIVE_PARSE({arg})')
    assert actual == expected
    assert len(actual) == len(EXAMPLES)
    assert actual[2] == ['SELF_BUFF_ATK', 'ALWAYS', 1]
    assert actual[3] == ['SELF_BUFF_ATK_DEF', 'ALWAYS', 7]
    assert actual[10] == ['IGNORE_ENEMY_DEF', 'ON_ATTACK', 1]
    assert actual[-4] == ['SELF_BUFF_ATK_DEF', 'ALWAYS', 2]
    assert actual[-2] == ['UNKNOWN', 'UNKNOWN', 0]
    assert actual[-1] == ['UNKNOWN', 'UNKNOWN', 0]


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.node
@pytest.mark.skipif(not shutil.which('node'), reason='Node.js unavailable')
def test_passive_valid_results_satisfy_source_csv_without_changing_attribute():
    schema = metadata('ability')
    rows = [
        ['1','名前','戦闘中、自身の攻撃力が常時上昇[超極大]', 'SELF_EVADE','ON_ENEMY_ATTACK','1','2'],
        ['2','名前','敵からの攻撃を回避する[超超高確率]', 'SELF_BUFF_ATK','ALWAYS','7',''],
        ['3','名前','自身の戦闘不能時、敵全体の防御力が低下[中]', 'SELF_BUFF_ATK','ALWAYS','7','0'],
    ]
    cases = json.dumps(rows, ensure_ascii=False)
    meta = json.dumps(schema, ensure_ascii=False)
    outputs = evaluate_js(PORT,
        f'{cases}.map(r=>MasterDescriptionParser.analyze("ability",r[2],r,{meta}))')
    updated = []
    for source, result in zip(rows, outputs):
        assert result['safe'] and result['warnings'] == []
        assert result['columns'] == [3, 4, 5]
        assert result['proposed'][2] == source[2]
        assert result['proposed'][6] == source[6], 'Attribute must not be inferred or overwritten'
        assert isinstance(result['raw'][2], int) and result['raw'][2] >= 1
        updated.append(result['proposed'])
    validate_rows('ability', updated)
    assert parse_csv('ability', csv_bytes('ability', updated)) == updated
    assert updated[0][5] == '7' and updated[1][5] == '5' and updated[2][5] == '2'


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.node
@pytest.mark.skipif(not shutil.which('node'), reason='Node.js unavailable')
def test_blank_unknown_and_invalid_level_never_become_auto_apply_candidates():
    rows = [
        ['1','名前',description,'SELF_BUFF_ATK','ALWAYS','3','1']
        for description in ('', '未対応説明文[中]', '敵からの攻撃を回避する[極大]')
    ]
    outputs = evaluate_js(PORT,
        f'{json.dumps(rows, ensure_ascii=False)}.map(r=>MasterDescriptionParser.analyze("ability",r[2],r,{json.dumps(metadata("ability"),ensure_ascii=False)}))')
    assert len(outputs) == 3
    assert all(not item['safe'] for item in outputs)
    assert all(item['proposed'][6] == '1' for item in outputs)
    assert outputs[0]['blank']
    assert all(item['warnings'] for item in outputs)


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromium unavailable')
def test_browser_ability_description_parse_preview_apply_save_reload(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    bridge = NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as p:
            browser = p.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width':1365,'height':900})
                errors = []
                page.on('pageerror',lambda e: errors.append(str(e)))
                page.expose_binding('native_request',lambda source,path,data=None: bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.on('dialog',lambda dialog:dialog.accept())
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=abilitymaster]').click()
                expect(page.locator('#master-csv-path')).to_have_value('out/assets/data/ability/ability_master.csv')
                page.locator('[data-action=master-csv-add]').click()
                page.locator('[data-master-col="1"]').fill('パッシブ')
                page.locator('[data-master-col="2"]').fill('敵からの攻撃を回避する[超超高確率]')
                page.locator('[data-master-col="6"]').select_option('3')
                page.locator('[data-action=master-desc-selected]').click()
                expect(page.locator('#master-desc-preview')).to_contain_text('適用候補1件')
                expect(page.locator('#master-desc-preview')).to_contain_text('SELF_EVADE')
                expect(page.locator('#master-desc-preview')).to_contain_text('ON_ENEMY_ATTACK')
                assert not (tmp_path/'out/assets/data/ability/ability_master.csv').exists(), 'No implicit save'
                page.locator('[data-action=master-desc-apply]').click()
                expect(page.locator('[data-master-col="3"]')).to_have_value('SELF_EVADE')
                expect(page.locator('[data-master-col="4"]')).to_have_value('ON_ENEMY_ATTACK')
                expect(page.locator('[data-master-col="5"]')).to_have_value('5')
                expect(page.locator('[data-master-col="6"]')).to_have_value('3')
                page.locator('[data-action=master-csv-validate]').click()
                expect(page.locator('#notification')).to_contain_text('検証成功')
                page.locator('[data-action=master-csv-save]').click()
                expect(page.locator('#master-csv-status')).to_contain_text('保存済み')
                output = parse_csv('ability',(tmp_path/'out/assets/data/ability/ability_master.csv').read_bytes())
                assert output == [['1','パッシブ','敵からの攻撃を回避する[超超高確率]', 'SELF_EVADE','ON_ENEMY_ATTACK','5','3']]
                assert not errors, errors
            finally:
                browser.close()
    finally:
        bridge._close()


@pytest.mark.browser
@pytest.mark.compatibility
@pytest.mark.skipif(not chromium_path(), reason='Chromium unavailable')
def test_browser_ability_bulk_only_updates_recognized_rows(tmp_path):
    playwright = pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    bridge = NativeBridge(tmp_path)
    try:
        with playwright.sync_playwright() as p:
            browser = p.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page = browser.new_page(viewport={'width':1365,'height':900})
                page.expose_binding('native_request',lambda source,path,data=None: bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.on('dialog',lambda dialog:dialog.accept())
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=abilitymaster]').click()
                page.locator('[data-action=master-csv-add]').click()
                page.locator('[data-master-col="2"]').fill('戦闘中、自身の防御力が常時上昇[大]')
                page.locator('[data-master-col="6"]').select_option('1')
                page.locator('[data-action=master-csv-add]').click()
                page.locator('[data-master-col="2"]').fill('未対応説明文[中]')
                page.locator('[data-master-col="3"]').select_option('SELF_EVADE')
                page.locator('[data-master-col="4"]').select_option('ON_ENEMY_ATTACK')
                page.locator('[data-master-col="5"]').select_option('2')
                page.locator('[data-action=master-desc-all]').click()
                expect(page.locator('#master-desc-preview')).to_contain_text('解析対象2件')
                expect(page.locator('#master-desc-preview')).to_contain_text('適用候補1件')
                expect(page.locator('#master-desc-preview')).to_contain_text('要確認1件')
                # Any edit after preview must invalidate all pending generated values.
                page.locator('[data-master-col="2"]').fill('別の未対応説明文[中]')
                expect(page.locator('#master-desc-preview')).to_be_empty()
                page.locator('[data-action=master-desc-all]').click()
                expect(page.locator('#master-desc-preview')).to_contain_text('適用候補1件')
                page.locator('[data-action=master-desc-apply]').click()
                page.locator('[data-master-index="0"]').click()
                expect(page.locator('[data-master-col="3"]')).to_have_value('SELF_BUFF_DEF')
                expect(page.locator('[data-master-col="4"]')).to_have_value('ALWAYS')
                expect(page.locator('[data-master-col="5"]')).to_have_value('3')
                expect(page.locator('[data-master-col="6"]')).to_have_value('1')
                page.locator('[data-master-index="1"]').click()
                expect(page.locator('[data-master-col="3"]')).to_have_value('SELF_EVADE')
                expect(page.locator('[data-master-col="4"]')).to_have_value('ON_ENEMY_ATTACK')
                expect(page.locator('[data-master-col="5"]')).to_have_value('2')
                assert not (tmp_path/'out/assets/data/ability/ability_master.csv').exists()
            finally:
                browser.close()
    finally:
        bridge._close()
