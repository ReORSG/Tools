"""Acceptance tests based on design/game/tactics_editor_csv_codes.md.
The editor must never infer battle-ready protobuf effects from editor labels.
"""
from __future__ import annotations

from browser_support import chromium_path

import shutil

import pytest

from server.extra_masters import csv_bytes, metadata, parse_csv, validate_rows
from server.tactics_csv_codes import TARGETS, effect_kind
from server.native_bridge import NativeBridge
from server.native_html import build_html


def row(**fields):
    data = dict(ID='42', Name='テスト', Description='内容', TP='10', Target='PARTY_ALL',
                LimitType='Time', Limit='5', Effect='BUFF_ATK', EffectLevel='5', Talent='0')
    data.update(fields)
    return list(data.values())


@pytest.mark.unit
def test_schema_is_confirmed_only_for_editor_and_exposes_choices():
    meta = metadata('tactics')
    assert meta['schema_status'] == 'confirmed_editor'
    assert not meta['runtime_ready']
    assert meta['columns'] == ('ID','Name','Description','TP','Target','LimitType','Limit','Effect','EffectLevel','Talent')
    assert 'ALLY_KO_PIERCE' in meta['choices']['Target']
    assert 'ON_DEFENSE_BUFF_ATK_DEF' in meta['choices']['Effect']
    assert meta['choices']['LimitType'] == ('', 'Time', 'Count')
    assert meta['choices']['Talent'] == ('0', '1')


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.parametrize('params', [
    dict(Target='PARTY_ALL|PARTY_ALL',Effect='BUFF_ATK|BUFF_SPEED',EffectLevel='5|1',LimitType='Time',Limit='4'),
    dict(Target='SELF|SELF|SELF',Effect='BLOCK_SURPRISE|BUFF_ATK|EVADE_CHANCE',EffectLevel='0|1|1',LimitType='Time',Limit='3'),
    dict(Target='GUILD_ALL|SELF',Effect='BUFF_GUILD_SCORE|BUFF_KIRIBAN_CB_CAP',EffectLevel='3|0',LimitType='Count',Limit='3'),
    dict(Target='PARTY_ALL',Effect='ON_DEFENSE_BUFF_ATK_DEF',EffectLevel='2',LimitType='Time',Limit='5'),
    dict(Target='SELF',Effect='ON_ENEMY_WIPE_RECOVER_BP',EffectLevel='5',LimitType='Count',Limit='8'),
    dict(Target='GUILD_ALL',Effect='RECOVER_BP_FIXED_20',EffectLevel='0',LimitType='',Limit='0'),
    dict(Target='ENEMY_CASTLE',Effect='DEBUFF_CASTLE_LV',EffectLevel='3',LimitType='Time',Limit='3'),
    dict(Target='ALLY_ALIVE_SLASH',Effect='RECOVER_HP_FULL_CHANCE',EffectLevel='1',LimitType='',Limit='0'),
    dict(Target='PARTY_ALL',Effect='BUFF_SPEED',EffectLevel='2',Talent='1'),
    dict(Target='SELF',Effect='RESERVE_TACTICS',EffectLevel='0',LimitType='',Limit='0'),
])
def test_spec_examples_roundtrip_no_loss(params):
    record = row(**params)
    assert validate_rows('tactics',[record])['rows'] == [record]
    assert parse_csv('tactics',csv_bytes('tactics',[record])) == [record]


@pytest.mark.unit
@pytest.mark.parametrize('params', [
    dict(Target='NOPE'), dict(Target='SELF||SELF',Effect='BUFF_ATK|BUFF_ATK|BUFF_ATK',EffectLevel='1||1'),
    dict(Effect='UNKNOWN'), dict(Effect='BAD_CODE'),
    dict(Target='SELF|SELF',Effect='BUFF_ATK',EffectLevel='1'),
    dict(Target='SELF|SELF',Effect='BUFF_ATK|BUFF_DEF',EffectLevel='1'),
    dict(Effect='EVADE_CHANCE',EffectLevel='6'),
    dict(Effect='REVIVE_CHANCE',EffectLevel='7'),
    dict(Effect='BLOCK_SURPRISE',EffectLevel='1'),
    dict(EffectLevel='8'), dict(EffectLevel='-1'), dict(EffectLevel=''),
    dict(LimitType='Minutes'), dict(LimitType='Count',Limit=''),
    dict(LimitType='',Limit='5'), dict(LimitType='Time',Limit='1.5'),
    dict(Talent='2'), dict(Talent=''), dict(TP='abc'),
])
def test_reject_malformed_editor_codes(params):
    with pytest.raises(ValueError):validate_rows('tactics',[row(**params)])


@pytest.mark.unit
def test_unparsed_description_is_editable_but_not_runtime_ready():
    record = row(Target='', Effect='', EffectLevel='0',LimitType='',Limit='0')
    check=validate_rows('tactics',[record])
    assert check['warnings'] and not check['runtime_ready']
    assert parse_csv('tactics',csv_bytes('tactics',[record])) == [record]


@pytest.mark.unit
def test_zero_unparsed_must_be_preserved_in_every_composite_position():
    record = row(Target='SELF|PARTY_ALL|PARTY_ALL',Effect='BLOCK_SURPRISE|BUFF_ATK|BUFF_DEF',EffectLevel='0|1|0')
    assert parse_csv('tactics',csv_bytes('tactics',[record]))[0][8] == '0|1|0'


@pytest.mark.unit
def test_all_target_labels_and_effect_classes():
    for target in TARGETS:
        validate_rows('tactics',[row(Target=target)])
    for effect in ('BUFF_ATK_DEF','DEBUFF_HATE','SCALE_ATTACK_COUNT_BUFF_ATK',
                   'ON_KIRIBAN_CB_BUFF_GUILD_SCORE','ON_CB_BUFF_POINTS','ON_BATTLE_BUFF_ATK'):
        assert effect_kind(effect) == 'strength'
        validate_rows('tactics',[row(Effect=effect)])
    assert effect_kind('ON_BATTLE_REVIVE_CHANCE') == 'chance'
    assert effect_kind('UNKNOWN') is None


@pytest.mark.unit
def test_tp_and_limit_game_boundaries():
    for params in ({'TP':'0'}, {'TP':'100'}, {'LimitType':'','Limit':'0'},
                   {'LimitType':'Count','Limit':'4294967295'}, {'LimitType':'Time','Limit':'71582788'}):
        record = row(**params)
        assert parse_csv('tactics',csv_bytes('tactics',[record])) == [record]
    for params in ({'TP':''}, {'TP':'101'}, {'LimitType':'','Limit':''},
                   {'LimitType':'','Limit':'1'}, {'Limit':'0'}, {'Limit':'71582789'},
                   {'LimitType':'Count','Limit':'4294967296'}):
        with pytest.raises(ValueError): validate_rows('tactics',[row(**params)])


@pytest.mark.browser
@pytest.mark.skipif(not chromium_path(), reason='Chromium not installed')
def test_tactics_composite_gui_add_save_reopen(tmp_path):
    pw=pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    (tmp_path/'assets/data').mkdir(parents=True)
    bridge=NativeBridge(tmp_path)
    try:
        with pw.sync_playwright() as p:
            browser=p.chromium.launch(headless=True,executable_path=chromium_path(),args=['--no-sandbox'])
            try:
                page=browser.new_page(viewport={'width':1280,'height':900})
                errors=[]
                page.on('pageerror',lambda exc: errors.append(str(exc)))
                page.expose_binding('native_request',lambda source,path,data=None:bridge.request(path,data))
                page.evaluate('window.pywebview={api:{request:(p,d)=>window.native_request(p,d)}}')
                page.on('dialog',lambda dialog:dialog.accept())
                page.set_content(build_html(),wait_until='domcontentloaded')
                page.locator('[data-route=tacticsmaster]').click()
                expect(page.locator('#master-csv-path')).to_have_value('out/assets/data/tactics/tactics_master.csv')
                page.locator('[data-action=master-csv-add]').click()
                # Retain all 10 CSV columns, choose known values, then add a composite.
                for index,value in enumerate(row(Target='',Effect='',EffectLevel='0')):
                    control=page.locator(f'[data-master-col="{index}"]')
                    if control.evaluate('(el)=>el.tagName') == 'SELECT': control.select_option(value)
                    else: control.fill(value)
                page.locator('#tactics-target-add').select_option('PARTY_ALL')
                page.locator('#tactics-effect-add').select_option('BUFF_ATK')
                page.locator('#tactics-level-add').select_option('5')
                page.locator('#tactics-effect-append').click()
                page.locator('#tactics-target-add').select_option('SELF')
                page.locator('#tactics-effect-add').select_option('EVADE_CHANCE')
                page.locator('#tactics-level-add').select_option('0')
                page.locator('#tactics-effect-append').click()
                expect(page.locator('[data-master-col="4"]')).to_have_value('PARTY_ALL|SELF')
                expect(page.locator('[data-master-col="7"]')).to_have_value('BUFF_ATK|EVADE_CHANCE')
                expect(page.locator('[data-master-col="8"]')).to_have_value('5|0')
                page.locator('[data-action=master-csv-save]').click()
                expect(page.locator('#master-csv-status')).to_contain_text('保存済み')
                data=(tmp_path/'out/assets/data/tactics/tactics_master.csv').read_bytes()
                saved=parse_csv('tactics',data)
                assert saved[0][4:10] == ['PARTY_ALL|SELF','Time','5','BUFF_ATK|EVADE_CHANCE','5|0','0']
                assert not errors,errors
            finally:browser.close()
    finally:bridge._close()
