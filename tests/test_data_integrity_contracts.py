"""Behavior-level contracts for previously under-tested data and filesystem failures.

Assertions use serialized results and actual files, not source text or CSS values.
All fixtures are synthetic; this is not a Windows WebView2 certification.
"""
from __future__ import annotations

import copy
import json
from pathlib import Path

import pytest

from engines.quest import quest_core
from server import scene_documents, storage
from server.native_bridge import NativeBridge
from server.storage import StorageError


QUEST_FIXTURE = Path(__file__).parent / 'fixtures' / 'quest' / '101.json'


@pytest.mark.unit
@pytest.mark.compatibility
def test_every_character_speed_survives_quest_json_roundtrip():
    """All 33 levels, not just the fastest and slowest, are valid persisted values."""
    original = json.loads(QUEST_FIXTURE.read_text(encoding='utf-8'))
    for level in range(33):
        document = copy.deepcopy(original)
        document['enemy_status']['9001']['speed'] = level
        encoded = quest_core.serialize_quest(document)
        reopened = quest_core.parse_json_bytes(encoded)
        assert reopened['enemy_status']['9001']['speed'] == level, level
        assert type(reopened['enemy_status']['9001']['speed']) is int, level
        assert quest_core.serialize_quest(reopened) == encoded, level


@pytest.mark.unit
@pytest.mark.parametrize('speed', [-1, 33, 0.5, True, None, 'SS9'])
def test_invalid_speed_never_serializes_as_a_valid_quest(speed):
    document = json.loads(QUEST_FIXTURE.read_text(encoding='utf-8'))
    document['enemy_status']['9001']['speed'] = speed
    errors = {finding.code for finding in quest_core.validate_quest(document)
              if finding.severity == 'error'}
    expected_code = 'QUEST_STATUS_MISSING_FIELD' if speed is None else 'QUEST_SPEED_VALUE'
    assert expected_code in errors
    with pytest.raises(quest_core.QuestError):
        quest_core.serialize_quest(document)


@pytest.mark.integration
def test_atomic_write_failure_keeps_original_bytes_and_removes_temp(tmp_path, monkeypatch):
    """A failed filesystem replacement must not partially replace the source."""
    original = b'previous valid document\n'
    first = storage.atomic_write(tmp_path, 'out/scene/old.json', original)
    target = tmp_path / 'out/scene/old.json'

    def fail_replace(source: str, destination: str) -> None:
        raise OSError('injected filesystem replacement error')

    with monkeypatch.context() as patch:
        patch.setattr(storage.os, 'replace', fail_replace)
        with pytest.raises(OSError, match='injected filesystem'):
            storage.atomic_write(tmp_path, 'out/scene/old.json',
                                 b'partial update', overwrite=True,
                                 expected_hash=first['sha256'])
    assert target.read_bytes() == original
    assert not list(target.parent.glob('.old.json.*.tmp'))
    backups = list(target.parent.glob('old.json.*.bak'))
    assert not backups


@pytest.mark.integration
def test_failed_scene_rename_does_not_lose_original_scene(tmp_path, monkeypatch):
    """The original document must remain valid if saving under a new name fails."""
    native = NativeBridge(tmp_path)
    try:
        original = {'version': 2, 'scene': 'original',
                    'assets': {'ui': {'image': {}, 'button': {}, 'toggle button': {}, 'window': {}},
                               'animation': {}, 'background': {}, 'se': {}, 'bgm': {}},
                    'asset_order': []}
        old_relative = 'out/scene/original.json'
        created = native.request('/api/document/save', {
            'tool': 'scene', 'path': old_relative, 'data': original,
        })
        assert created['ok'], created
        source = tmp_path / old_relative
        initial = source.read_bytes()

        def fail_save(*args, **kwargs):
            raise StorageError('injected destination write failure')

        renamed = copy.deepcopy(original)
        renamed['scene'] = 'renamed'
        with monkeypatch.context() as patch:
            patch.setattr(scene_documents, 'atomic_write', fail_save)
            result = native.request('/api/document/save', {
                'tool': 'scene', 'path': old_relative, 'data': renamed,
                'expected_sha256': created['data']['sha256'], 'overwrite': True,
            })
        assert result['ok'] is False
        assert source.read_bytes() == initial
        assert not (tmp_path / 'out/scene/renamed.json').exists()
        reopened = native.request('/api/document/open', {'tool': 'scene', 'path': old_relative})
        assert reopened['ok'] and reopened['data']['data']['scene'] == 'original'
    finally:
        native._close()


@pytest.mark.integration
@pytest.mark.parametrize('route', ['/api/scene/folder?kind=image', '/api/viewer/folder'])
def test_material_folder_navigation_is_scoped_and_hides_symlink_entries(tmp_path, route):
    image_root = tmp_path / 'assets/image'
    (image_root / 'visible').mkdir(parents=True)
    (image_root / '.private').mkdir()
    (image_root / 'visible' / 'image.png').write_bytes(b'png contents are not decoded during listing')
    (image_root / 'visible' / 'animation.plist').write_text('<plist/>', encoding='utf-8')
    try:
        (image_root / 'shortcut').symlink_to(image_root / 'visible', target_is_directory=True)
    except (OSError, NotImplementedError):
        pass
    native = NativeBridge(tmp_path)
    try:
        listing = native.request(f'{route}&directory=assets%2Fimage' if '?' in route
                                 else f'{route}?directory=assets%2Fimage')
        assert listing['ok'], listing
        assert [item['name'] for item in listing['data']['directories']] == ['visible']
        for invalid in ('assets%2Fimage%2F..', '%2Ftmp', 'assets%2Fimage%2Fshortcut',
                        'assets%2Fimage%2Fmissing', 'assets%2F%2E%2E%2Fout'):
            path = f'{route}&directory={invalid}' if '?' in route else f'{route}?directory={invalid}'
            assert not native.request(path)['ok'], (route, invalid)
        child = native.request((f'{route}&directory=assets%2Fimage%2Fvisible'
                                if '?' in route else f'{route}?directory=assets%2Fimage%2Fvisible'))
        assert child['ok'], child
        expected = 'image.png' if 'scene' in route else 'animation.plist'
        assert [item['name'] for item in child['data']['files']] == [expected]
    finally:
        native._close()


@pytest.mark.browser
def test_browser_metadata_and_public_export(tmp_path):
    from browser_support import chromium_path
    if not chromium_path():
        pytest.skip('Chromiumがありません')
    pytest.importorskip('playwright.sync_api')
    from playwright.sync_api import expect
    from support import open_browser
    doc = {'clear_rewards': [], 'enemy_status': {'5': {'objecttype':0,'animationeffect':0,'attribute':0,'hp':10,'attack':1,'defense':1,'speed':0,'skill1':1,'skill2':0,'gold':0}},'wave1':{'placement':{'mode':'fixed','slots':{'1':{'bosstype':0,'id':5,'multi':[],'drop':{'1':{'probability':1,'count':1}}}}}}}
    doc['wave2'] = {'placement':{'mode':'auto','min_count':1,'max_count':1,'candidates':[{'id':5,'drop':{'1':{'probability':1,'count':1}},'bosstype':0},{'id':5,'drop':{'1':{'probability':1,'count':1}},'bosstype':0}]}}
    quest = tmp_path/'out/quest/7.json'
    quest.parent.mkdir(parents=True)
    quest.write_bytes(quest_core.serialize_quest(doc))
    native,play,browser,page,errors,requests = open_browser(tmp_path)
    try:
        page.locator('[data-route=quest]').click()
        page.locator('.quest-file-open').first.click()
        page.locator('[data-action=quest-metadata]').click()
        dialog = page.get_by_role('dialog',name='Quest分類・表示設定')
        expect(dialog).to_be_visible()
        dialog.locator('select[data-meta-field="0"]').select_option('1')
        dialog.locator('input[data-meta-field="1"]').fill('-2147483648')
        dialog.locator('select[data-meta-field="2"]').select_option('3')
        dialog.locator('select[data-meta-field="3"]').select_option('2')
        dialog.locator('select[data-meta-field="4"]').select_option('3')
        dialog.locator('[data-action=submit]').click()
        expect(dialog).not_to_be_visible()
        assert quest.read_bytes() == quest_core.serialize_quest(doc)
        page.locator('[data-action=doc-save]').click()
        expect(page.locator('[data-action=doc-save]')).to_be_disabled()
        saved = json.loads(quest.read_text())
        assert saved['enemy_status']['5']['objecttype'] == 1
        assert saved['enemy_status']['5']['animationeffect'] == -2147483648
        assert saved['wave1']['placement']['slots']['1']['bosstype'] == 3
        assert [row['bosstype'] for row in saved['wave2']['placement']['candidates']] == [2,3]
        page.locator('#quest-wave').select_option('wave2')
        page.locator('[data-enemy="1"]').click()
        expect(page.locator('#quest-status-bosstype')).to_have_value('3')
        page.locator('#quest-status-bosstype').select_option('0')
        page.locator('[data-action=doc-save]').click()
        expect(page.locator('[data-action=doc-save]')).to_be_disabled()
        saved = json.loads(quest.read_text())
        assert [row['bosstype'] for row in saved['wave2']['placement']['candidates']] == [2,0]
        assert not (tmp_path/'out/data/quest_metadata').exists()
        page.locator('[data-action=quest-clear-rewards]').click()
        reward_dialog = page.get_by_role('dialog',name='初回クリア報酬')
        for count in ('2','3'):
            reward_dialog.locator('[data-action=add-clear-reward]').click()
            reward_dialog.locator('[data-reward-id]').last.fill('1')
            reward_dialog.locator('[data-reward-count]').last.fill(count)
        reward_dialog.locator('[data-action=submit]').click()
        expect(reward_dialog).not_to_be_visible()
        page.locator('[data-action=doc-save]').click()
        expect(page.locator('[data-action=doc-save]')).to_be_disabled()
        assert json.loads(quest.read_text())['clear_rewards'] == [{'item_id':1,'count':2},{'item_id':1,'count':3}]
        page.locator('[data-route=home]').click()
        page.locator('[data-action=public-data-export]').click()
        dialog = page.get_by_role('dialog', name='公開データ出力')
        expect(dialog).to_contain_text('Name/Descriptionを含む内容を保持')
        expect(dialog.locator('#public-rewards')).to_have_count(0)
        dialog.locator('#public-quests').check()
        dialog.locator('#public-dictionaries').check()
        expect(dialog.locator('#public-rewards')).to_have_count(0)
        page.locator('[data-action=submit]').click()
        expect(page.locator('.dialog-error')).to_be_visible()
        assert not list((tmp_path/'exports').glob('*.zip'))
        assert not errors, errors
        assert not requests, requests
    finally:
        browser.close()
        play.stop()
        native._close()
