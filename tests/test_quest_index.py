"""Quest index IDs are filename-derived; editor-only titles never enter quest JSON."""
from __future__ import annotations

import json
from pathlib import Path

import pytest

from server.native_bridge import NativeBridge


def setup_quests(tmp_path: Path):
    service = NativeBridge(tmp_path)
    folder = tmp_path / 'out/quest'
    first = b'{"clear_rewards": [], "enemy_status":{},"wave1":{"placement":{"mode":"fixed","slots":{}}}}\n'
    second = b'{"clear_rewards": [], "enemy_status":{},"wave1":{"placement":{"mode":"fixed","slots":{}}},"wave2":{"placement":{"mode":"fixed","slots":{}}}}\n'
    (folder/'10.json').write_bytes(first)
    (folder/'42.json').write_bytes(second)
    return service, first, second


def call(service, route, data=None):
    result = service.request(route, data)
    assert result['ok'], result
    return result['data']


@pytest.mark.integration
def test_index_numeric_sort_next_free_and_unmanaged_file(tmp_path):
    service, first, second = setup_quests(tmp_path)
    (tmp_path/'out/quest/notes.json').write_text('{}')
    index = call(service, '/api/quest/index')
    assert [i['id'] for i in index['items']] == [10,42]
    assert index['next_id'] == 43
    assert index['unmanaged_files'] == ['notes.json']
    assert [i['title'] for i in index['items']] == ['', '']


@pytest.mark.integration
def test_titles_are_not_written_into_quest_json(tmp_path):
    service, first, second = setup_quests(tmp_path)
    current = call(service, '/api/quest/index')
    updated = call(service, '/api/quest/title', {'id':10,'title':'海辺のクエスト','revision':current['revision']})
    assert updated['items'][0]['title'] == '海辺のクエスト'
    assert (tmp_path/'out/quest/10.json').read_bytes() == first
    names = tmp_path/'out/.development_tool_suite/quest_titles.json'
    assert json.loads(names.read_text())['titles'] == {'10':'海辺のクエスト'}
    raw_json = names.read_bytes()
    assert raw_json == json.dumps(json.loads(raw_json), ensure_ascii=False, separators=(',', ':')).encode('utf-8')
    assert call(service, '/api/quest/index')['items'][0]['title'] == '海辺のクエスト'
    empty = call(service, '/api/quest/title', {'id':10,'title':'','revision':updated['revision']})
    assert empty['items'][0]['title'] == ''
    assert '10' not in json.loads(names.read_text())['titles']


@pytest.mark.integration
def test_reorder_reassigns_file_ids_and_following_titles(tmp_path):
    service, first, second = setup_quests(tmp_path)
    before = call(service, '/api/quest/index')
    before = call(service, '/api/quest/title', {'id':42,'title':'第二の冒険','revision':before['revision']})
    reordered = call(service, '/api/quest/reorder', {'ordered_paths':[
        'out/quest/42.json','out/quest/10.json'], 'revision':before['revision']})
    assert [e['id'] for e in reordered['items']] == [1,2]
    assert [e['title'] for e in reordered['items']] == ['第二の冒険','']
    assert (tmp_path/'out/quest/1.json').read_bytes() == second
    assert (tmp_path/'out/quest/2.json').read_bytes() == first
    assert not (tmp_path/'out/quest/10.json').exists()
    assert not (tmp_path/'out/quest/42.json').exists()
    assert json.loads((tmp_path/'out/.development_tool_suite/quest_titles.json').read_text())['titles'] == {'1':'第二の冒険'}
    backups = tmp_path/reordered['backup_folder']
    assert (backups/'10.json').read_bytes() == first
    assert (backups/'42.json').read_bytes() == second


@pytest.mark.integration
def test_reorder_rejects_stale_revision_and_missing_or_duplicate_entries(tmp_path):
    service, first, second = setup_quests(tmp_path)
    before = call(service, '/api/quest/index')
    denied = service.request('/api/quest/reorder', {'ordered_paths':['out/quest/10.json','out/quest/10.json'],'revision':before['revision']})
    assert not denied['ok']
    denied = service.request('/api/quest/reorder', {'ordered_paths':['out/quest/10.json'],'revision':before['revision']})
    assert not denied['ok']
    (tmp_path/'out/quest/10.json').write_bytes(b'changed')
    denied = service.request('/api/quest/reorder', {'ordered_paths':['out/quest/42.json','out/quest/10.json'],'revision':before['revision']})
    assert not denied['ok']
    assert (tmp_path/'out/quest/10.json').read_bytes() == b'changed'


@pytest.mark.integration
def test_titles_validate_id_and_characters(tmp_path):
    service, _, _ = setup_quests(tmp_path)
    original = call(service, '/api/quest/index')
    for id_value, title in [(9,'invalid'),(10,'a'*81),(10,'line\nfeed')]:
        result = service.request('/api/quest/title',{'id':id_value,'title':title,'revision':original['revision']})
        assert not result['ok']
    assert not (tmp_path/'out/.development_tool_suite/quest_titles.json').exists()


@pytest.mark.integration
def test_existing_quest_validation_and_new_file_do_not_get_titles(tmp_path):
    service, first, second = setup_quests(tmp_path)
    existing = call(service, '/api/document/open', {'tool':'quest','path':'out/quest/10.json'})
    assert existing['data'] == json.loads(first)
    assert not service.request('/api/document/save', {'tool':'quest','path':'out/quest/9.json','data':{'name':'not allowed'}})['ok']
    valid = json.loads((Path(__file__).parent/'fixtures/quest/101.json').read_text(encoding='utf-8'))
    good = call(service, '/api/document/save', {'tool':'quest','path':'out/quest/1.json','data':valid})
    assert good['path'] == 'out/quest/1.json'
    assert json.loads((tmp_path/'out/quest/1.json').read_text()) == valid


@pytest.mark.integration
def test_unsaved_draft_remains_available_after_id_reassignment(tmp_path):
    service, first, second = setup_quests(tmp_path)
    old_path = 'out/quest/42.json'
    draft = call(service, '/api/draft/save', {
        'tool':'quest', 'path':old_path,
        'data':json.loads(second),
        'source_sha256':call(service, '/api/quest/index')['items'][1]['sha256'],
    })
    assert (tmp_path/'out'/draft['draft']).exists()
    index = call(service, '/api/quest/index')
    result = call(service, '/api/quest/reorder', {'ordered_paths':[old_path,'out/quest/10.json'], 'revision':index['revision']})
    recovered = call(service, '/api/draft?tool=quest&path=out/quest/1.json')
    assert recovered['draft']['source_path'] == 'out/quest/1.json'
    assert recovered['draft']['data'] == json.loads(second)
    previous = call(service, '/api/draft?tool=quest&path='+old_path)
    assert previous['draft'] is None


@pytest.mark.integration
def test_reorder_rolls_back_every_file_on_partial_write_failure(tmp_path, monkeypatch):
    from server import quest_index
    service, first, second = setup_quests(tmp_path)
    before = call(service, '/api/quest/index')
    old_atomic = quest_index._atomic_bytes
    calls = {'count': 0}
    def fail_once(target, content):
        calls['count'] += 1
        if calls['count'] == 2:
            raise OSError('simulated write error')
        return old_atomic(target,content)
    monkeypatch.setattr(quest_index, '_atomic_bytes', fail_once)
    response = service.request('/api/quest/reorder', {'ordered_paths':[
        'out/quest/42.json','out/quest/10.json'], 'revision':before['revision']})
    assert not response['ok']
    assert (tmp_path/'out/quest/10.json').read_bytes() == first
    assert (tmp_path/'out/quest/42.json').read_bytes() == second
    assert not (tmp_path/'out/quest/1.json').exists()
    assert not (tmp_path/'out/quest/2.json').exists()
