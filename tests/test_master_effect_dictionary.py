"""Behavioral tests for editable phrase/code mappings and data safety."""
from __future__ import annotations

from browser_support import chromium_path

import json
import shutil
import subprocess
from pathlib import Path

import pytest

from server import master_effect_dictionary as dictionary
from server.native_bridge import NativeBridge
from server.native_html import build_html

ROOT = Path(__file__).resolve().parents[1]
PARSER = ROOT / 'tests' / 'fixtures' / 'master_description_parser.js'


def rule(kind: str, phrase='新しい効果[{power}]', effect=None, level_kind='strength'):
    if kind == 'skill':
        values = dict(MainEffect=effect or 'NEW_SKILL_EFFECT', SubEffect='', MainEffectLevel='{power}', SubEffectLevel='0', ProbabilityLevel='0')
    elif kind == 'ability':
        values = dict(Effect=effect or 'NEW_ABILITY_EFFECT', Condition='ALWAYS', EffectLevel='{power}')
    else:
        values = dict(Target='PARTY_ALL', LimitType='', Limit='0', Effect=effect or 'NEW_TACTIC_EFFECT', EffectLevel='{power}', Talent='0')
    if '{power}' not in phrase:
        values['MainEffectLevel' if kind == 'skill' else 'EffectLevel'] = '3'
    return dict(phrase=phrase, values=values, level_kind=level_kind)


def bridge(root):
    return NativeBridge(root)


def invoke(b, op, obj):
    result = b.request(op, obj)
    assert result['ok'], result
    return result['data']


def js_analysis(kind, phrase, schema, row):
    if not shutil.which('node'):
        pytest.skip('Node.js is required')
    payload = json.dumps(dict(kind=kind, phrase=phrase, schema=schema, row=row), ensure_ascii=False)
    script = f'''const fs=require('fs'),vm=require('vm');const ctx=vm.createContext({{}});
       vm.runInContext(fs.readFileSync({json.dumps(str(PARSER))},'utf8'),ctx);
       const q={payload};
       console.log(vm.runInContext('JSON.stringify(MasterDescriptionParser.analyze('+JSON.stringify(q.kind)+','+JSON.stringify(q.phrase)+','+JSON.stringify(q.row)+','+JSON.stringify(q.schema)+'))',ctx));'''
    result = subprocess.run(['node','-e',script],capture_output=True,text=True,timeout=15,check=True)
    return json.loads(result.stdout)


@pytest.mark.node
@pytest.mark.integration
@pytest.mark.compatibility
@pytest.mark.parametrize('kind', ['skill','ability','tactics'])
def test_register_new_effect_parses_and_roundtrips_csv(tmp_path,kind):
    b = bridge(tmp_path)
    try:
        initial = invoke(b,'/api/master-csv/schema',{'kind':kind})
        entry = rule(kind)
        saved = invoke(b,'/api/master-effects/save',{'kind':kind,'rules':[entry],'expected_sha256':None})
        assert saved['backup'] is None
        schema = invoke(b,'/api/master-csv/schema',{'kind':kind})
        assert len(schema['dictionary_rules']) == 1
        fields = {'skill':('MainEffect','NEW_SKILL_EFFECT'), 'ability':('Effect','NEW_ABILITY_EFFECT'), 'tactics':('Effect','NEW_TACTIC_EFFECT')}
        field, token = fields[kind]
        assert token not in initial['choices'][field]
        assert token in schema['choices'][field]
        rows = {
            'skill':['1','Name','新しい効果[大]','', '', '0','0','0'],
            'ability':['1','Name','新しい効果[大]','','','0',''],
            'tactics':['1','Name','新しい効果[大]','3','','','','','0','0'],
        }
        parsed = js_analysis(kind,'新しい効果[大]',schema,rows[kind])
        assert parsed['safe'], parsed['warnings']
        assert parsed['proposed'][schema['columns'].index(field)] == token
        assert parsed['proposed'][schema['columns'].index('EffectLevel' if kind != 'skill' else 'MainEffectLevel')] == '3'
        assert invoke(b,'/api/master-csv/validate',{'kind':kind,'rows':[parsed['proposed']]})['valid']
        dest = f'out/data/{kind}/{kind}_master.csv'
        invoke(b,'/api/master-csv/save',{'kind':kind,'path':dest,'rows':[parsed['proposed']],'expected_sha256':None})
        result = invoke(b,'/api/master-csv/open',{'kind':kind,'path':dest})
        assert result['rows'] == [parsed['proposed']]
    finally:
        b._close()


@pytest.mark.node
@pytest.mark.integration
def test_dictionary_override_existing_gas_rule_without_changing_original_parser(tmp_path):
    b = bridge(tmp_path)
    try:
        schema = invoke(b,'/api/master-csv/schema',{'kind':'skill'})
        row = ['1','','敵単体攻撃[大]','', '', '0','0','0']
        assert js_analysis('skill',row[2],schema,row)['proposed'][3] == 'ENEMY_ONE_ATTACK'
        new_rule = rule('skill', '敵単体攻撃[大]','USER_OVERRIDE_ATTACK')
        new_rule['values']['MainEffectLevel'] = '3'
        invoke(b,'/api/master-effects/save',{'kind':'skill','rules':[new_rule],'expected_sha256':None})
        schema = invoke(b,'/api/master-csv/schema',{'kind':'skill'})
        assert js_analysis('skill',row[2],schema,row)['proposed'][3] == 'USER_OVERRIDE_ATTACK'
        assert js_analysis('skill','敵単体攻撃[中]',schema,row)['proposed'][3] == 'ENEMY_ONE_ATTACK'
    finally:b._close()


@pytest.mark.node
@pytest.mark.integration
def test_parameterized_description_matches_levels_but_not_unrelated_text(tmp_path):
    b=bridge(tmp_path)
    try:
        entry=rule('skill','追加効果{power}と{power2}、確率{probability}')
        entry['values'].update(MainEffectLevel='{power}',SubEffectLevel='{power2}',ProbabilityLevel='{probability}')
        invoke(b,'/api/master-effects/save',{'kind':'skill','rules':[entry],'expected_sha256':None})
        schema=invoke(b,'/api/master-csv/schema',{'kind':'skill'})
        row=['2','','','', '', '0','0','0']
        result=js_analysis('skill','追加効果大と小、確率超高',schema,row)
        assert result['raw'] == ['NEW_SKILL_EFFECT','',3,1,4]
        assert result['safe']
        missing=js_analysis('skill','別の文章：追加効果大と小、確率超高',schema,row)
        assert not missing['safe']
    finally:b._close()


@pytest.mark.integration
@pytest.mark.parametrize('kind,modify,problem',[
  ('ability',lambda r: r.update(phrase=''),'効果説明文'),
  ('skill',lambda r: r['values'].update(MainEffect='snake_case'),'効果コード'),
  ('skill',lambda r: r['values'].update(MainEffectLevel='9'),'段階値'),
  ('skill',lambda r: r.update(phrase='abc{anything}'),'変数'),
  ('ability',lambda r: r['values'].update(Condition='MIXED CASE'),'効果コード'),
  ('tactics',lambda r: r['values'].update(Target='SELF|PARTY_ALL'),'要素数'),
  ('tactics',lambda r: (r.update(level_kind='control'),r['values'].update(EffectLevel='1')),'制御系'),
  ('tactics',lambda r: (r.update(level_kind='chance'),r['values'].update(EffectLevel='7')),'段階値'),
])
def test_dictionary_rejects_invalid_rules_without_writing_file(tmp_path,kind,modify,problem):
    b=bridge(tmp_path)
    try:
        entry=rule(kind)
        modify(entry)
        result=b.request('/api/master-effects/save',{'kind':kind,'rules':[entry],'expected_sha256':None})
        assert not result['ok'] and problem in result['detail'],result
        assert not (tmp_path/dictionary.FILE).exists()
    finally:b._close()


@pytest.mark.integration
def test_duplicate_phrases_rejected_after_nfkc_normalization(tmp_path):
    b=bridge(tmp_path)
    try:
        entries=[rule('ability','新規効果 [大]'),rule('ability','新規効果［大］')]
        result=b.request('/api/master-effects/save',{'kind':'ability','rules':entries,'expected_sha256':None})
        assert not result['ok'] and '重複' in result['detail']
    finally:b._close()


@pytest.mark.integration
def test_conflict_backup_and_independent_kind_changes(tmp_path):
    b=bridge(tmp_path)
    try:
        first=invoke(b,'/api/master-effects/save',{'kind':'ability','rules':[rule('ability')],'expected_sha256':None})
        obsolete=b.request('/api/master-effects/save',{'kind':'skill','rules':[rule('skill')],'expected_sha256':None})
        assert not obsolete['ok'] and '更新' in obsolete['detail']
        second=invoke(b,'/api/master-effects/save',{'kind':'skill','rules':[rule('skill')],'expected_sha256':first['sha256']})
        assert second['backup'] and (tmp_path/second['backup']).exists()
        original=invoke(b,'/api/master-effects/open',{'kind':'ability'})
        assert original['rules'] == [rule('ability')]
        assert invoke(b,'/api/master-effects/open',{'kind':'skill'})['rules'] == [rule('skill')]
        assert (tmp_path/dictionary.FILE).is_file()
        raw_json = (tmp_path/dictionary.FILE).read_bytes()
        assert raw_json == json.dumps(json.loads(raw_json), ensure_ascii=False, separators=(',', ':')).encode('utf-8')
    finally:b._close()


@pytest.mark.integration
def test_removed_custom_code_does_not_silently_pass_master_validation(tmp_path):
    b=bridge(tmp_path)
    try:
        saved=invoke(b,'/api/master-effects/save',{'kind':'ability','rules':[rule('ability')],'expected_sha256':None})
        row=['1','','新しい効果[大]','NEW_ABILITY_EFFECT','ALWAYS','3','']
        assert invoke(b,'/api/master-csv/validate',{'kind':'ability','rows':[row]})['valid']
        invoke(b,'/api/master-effects/save',{'kind':'ability','rules':[],'expected_sha256':saved['sha256']})
        result=b.request('/api/master-csv/validate',{'kind':'ability','rows':[row]})
        assert not result['ok'] and '未定義' in result['detail'] and 'NEW_ABILITY_EFFECT' in result['detail']
    finally:b._close()


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(),reason='Chromium unavailable')
def test_browser_dictionary_edit_parse_save_and_reload(tmp_path):
    sync=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    b=bridge(tmp_path)
    try:
        with sync.sync_playwright() as p:
            browser=p.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1400,'height':900})
                errors=[]
                page.on('pageerror',lambda e:errors.append(str(e)))
                page.expose_binding('native_request',lambda src,path,data=None:b.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.on('dialog',lambda d:d.accept())
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=abilitymaster]').click()
                page.locator('[data-action=effect-toggle]').click()
                expect(page.locator('#master-effects-host')).to_contain_text('説明文・効果コード辞書')
                page.locator('[data-action=effect-add]').click()
                page.locator('[data-rule-phrase]').fill('新しい効果[{power}]')
                page.locator('[data-rule-field=Effect]').fill('NEW_ABILITY_EFFECT')
                page.locator('[data-rule-field=Condition]').fill('ALWAYS')
                page.locator('[data-rule-field=EffectLevel]').fill('{power}')
                page.locator('[data-action=effect-save]').click()
                expect(page.locator('#master-effect-status')).to_contain_text('保存済み')
                page.locator('[data-action=master-csv-add]').click()
                page.locator('[data-master-col="1"]').fill('能力名')
                page.locator('[data-master-col="2"]').fill('新しい効果[極大]')
                page.locator('[data-action=master-desc-selected]').click()
                expect(page.locator('#master-desc-preview')).to_contain_text('適用候補1件')
                page.locator('[data-action=master-desc-apply]').click()
                expect(page.locator('[data-master-col="3"]')).to_have_value('NEW_ABILITY_EFFECT')
                expect(page.locator('[data-master-col="5"]')).to_have_value('6')
                page.locator('[data-action=master-csv-save]').click()
                expect(page.locator('#master-csv-status')).to_contain_text('保存済み')
                page.locator('[data-route=skillmaster]').click()
                page.locator('[data-route=abilitymaster]').click()
                page.locator('[data-action=effect-toggle]').click()
                expect(page.locator('[data-rule-field=Effect]')).to_have_value('NEW_ABILITY_EFFECT')
                assert not errors,errors
            finally:browser.close()
    finally:b._close()


@pytest.mark.integration
def test_tactics_effect_type_conflicts_are_rejected_before_file_change(tmp_path):
    b=bridge(tmp_path)
    try:
        normal=rule('tactics','新効果1[{power}]',effect='NEW_EFFECT')
        chance=rule('tactics','新効果2[{probability}]',effect='NEW_EFFECT',level_kind='chance')
        chance['values']['EffectLevel']='{probability}'
        rejected=b.request('/api/master-effects/save',{'kind':'tactics','rules':[normal,chance],'expected_sha256':None})
        assert not rejected['ok'] and '段階種別' in rejected['detail']
        assert not (tmp_path/dictionary.FILE).exists()
        known=rule('tactics',effect='BLOCK_SURPRISE',level_kind='strength')
        known['values']['EffectLevel']='0'
        rejected=b.request('/api/master-effects/save',{'kind':'tactics','rules':[known],'expected_sha256':None})
        assert not rejected['ok'] and '段階種別' in rejected['detail']
    finally:b._close()


@pytest.mark.node
@pytest.mark.integration
def test_literal_metacharacters_are_not_regex_and_optional_unknown_outputs_are_blocked(tmp_path):
    b=bridge(tmp_path)
    try:
        item=rule('ability',phrase='[攻撃] (1+2).* が上昇 [{power}]')
        invoke(b,'/api/master-effects/save',{'kind':'ability','rules':[item],'expected_sha256':None})
        schema=invoke(b,'/api/master-csv/schema',{'kind':'ability'})
        row=['1','','','','','0','']
        ok=js_analysis('ability','[攻撃] (1+2).* が上昇 [小]',schema,row)
        assert ok['raw'] == ['NEW_ABILITY_EFFECT','ALWAYS',1]
        assert not js_analysis('ability','攻撃 1+2XXXXX が上昇 [小]',schema,row)['safe']
    finally:b._close()


@pytest.mark.node
@pytest.mark.integration
def test_tactics_mixed_effect_types_and_multi_levels(tmp_path):
    b=bridge(tmp_path)
    try:
        entry=rule('tactics',phrase='攻撃力{power}と回避{probability}',effect='NEW_BUFF_ATK|NEW_EVADE',level_kind='strength|chance')
        entry['values'].update(Target='SELF|SELF',EffectLevel='{power}|{probability}')
        invoke(b,'/api/master-effects/save',{'kind':'tactics','rules':[entry],'expected_sha256':None})
        schema=invoke(b,'/api/master-csv/schema',{'kind':'tactics'})
        row=['1','','攻撃力極大と回避超高','3','','','','','0','0']
        result=js_analysis('tactics',row[2],schema,row)
        assert result['safe'],result['warnings']
        assert result['proposed'][7]=='NEW_BUFF_ATK|NEW_EVADE'
        assert result['proposed'][8]=='6|4'
        assert invoke(b,'/api/master-csv/validate',{'kind':'tactics','rows':[result['proposed']]})['valid']
        incompatible=result['proposed'].copy()
        incompatible[8]='6|6'
        error=b.request('/api/master-csv/validate',{'kind':'tactics','rows':[incompatible]})
        assert not error['ok'] and '期待0～5' in error['detail'] and '6' in error['detail']
    finally:b._close()
