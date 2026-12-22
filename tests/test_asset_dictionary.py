"""Direct dispatch tests for the extension dictionary generator."""
from __future__ import annotations

import json
from pathlib import Path

import pytest

from server.native_bridge import NativeBridge
from server.asset_dictionary import EXTENSIONS, OUTPUT_NAME, OUTPUT_ROOT, collect


@pytest.fixture
def workspace(tmp_path: Path):
    bridge = NativeBridge(tmp_path)
    assets = tmp_path / 'assets'
    (assets / 'a').mkdir()
    (assets / 'b').mkdir()
    (assets / 'a/sample.png').write_bytes(b'one')
    (assets / 'b/sample.png').write_bytes(b'two')
    (assets / 'a/singleton.PNG').write_bytes(b'unique')
    (assets / 'a/character.ExportJson').write_text('{}')
    (assets / 'a/ignore.xyz').write_text('ignored')
    yield tmp_path, bridge
    bridge._close()


@pytest.mark.unit
def test_collect_grouping_and_hashes(workspace):
    root, _ = workspace
    records, summary = collect(root)
    assert summary['files'] == 4
    png = records['.png']
    assert png['directories'] == ['./assets/a', './assets/b']
    assert png['files']['singleton.PNG'] == [0]
    assert png['files']['sample.png'] == [0, 1]
    duplicates = png['hash_groups']['sample.png']
    assert len(duplicates) == 2 and {index for group in duplicates.values() for index in group} == {0, 1}
    assert records['.exportjson']['files']['character.ExportJson'] == [0]
    assets=root/'assets'
    for filename in ('日本語.png','日本語.json','日本語.css','日本語.html','日本語.js','.versions/hidden.png','.VERSIONS/hidden.png','assets/other.png'):
        path=assets/filename;path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(b'x')
        with pytest.raises(ValueError):collect(root)
        path.unlink()
    (assets/'a/ ok  (1) .png').write_bytes(b'valid')
    (assets/'a/Hero..v2.PNG').write_bytes(b'valid')
    (assets/'a/name.v2.json').write_bytes(b'{}')
    records,_=collect(root)
    assert records['.png']['files'][' ok  (1) .png']==[0]
    assert records['.png']['files']['Hero..v2.PNG']==[0]
    assert records['.json']['files']['name.v2.json']==[0]
    (assets/'b/NAME.v2.JSON').write_bytes(b'{}')
    records,_ = collect(root)
    assert records['.json']['files'] == {'name.v2.json':[0], 'NAME.v2.JSON':[1]}
    assert set(records['.json']['hash_groups']) == {'name.v2.json', 'NAME.v2.JSON'}


@pytest.mark.unit
def test_dictionary_generate_backup_and_unchanged(workspace):
    root, client = workspace
    original = (root / 'assets/a/sample.png').read_bytes()
    before = client.request('/api/dictionary/preview', {})
    assert before['ok'], before
    initial = before['data']
    assert len(initial['extensions']) == 10 and initial['files'] == 4
    assert not client.request('/api/dictionary/generate', {
        'expected_sha256': initial['expected_sha256'],
    })['ok']
    generated = client.request('/api/dictionary/generate', {
        'confirmation': 'replace_generated_dictionaries',
        'expected_sha256': initial['expected_sha256'],
    })
    assert generated['ok'] and len(generated['data']['written']) == 10
    expected_paths = {f'{OUTPUT_ROOT}/{ext[1:]}/{OUTPUT_NAME}' for ext in EXTENSIONS}
    assert set(initial['expected_sha256']) == expected_paths
    assert {record['path'] for record in generated['data']['written']} == expected_paths
    assert {row['relative_path'] for row in initial['extensions']} == expected_paths
    assert all((root / path).is_file() for path in expected_paths)
    for path in expected_paths:
        raw = (root / path).read_bytes()
        assert raw == json.dumps(json.loads(raw), ensure_ascii=False, separators=(',', ':')).encode('utf-8')
    assert not (root / 'out/png/assets_dict.json').exists()
    assert (root / 'assets/a/sample.png').read_bytes() == original
    png = root / 'out/dict/png/assets_dict.json'
    assert set(json.loads(png.read_text())['files']) == {'sample.png', 'singleton.PNG'}
    assert (root / 'out/dict/exportjson/assets_dict.json').is_file()
    assert client.request('/api/dictionary/preview', {})['data']['changes'] == []
    (root / 'assets/a/sample.png').write_bytes(b'new')
    change = client.request('/api/dictionary/preview', {})['data']
    assert change['changes'] == ['out/dict/png/assets_dict.json']
    before_data = png.read_bytes()
    saved = client.request('/api/dictionary/generate', {
        'confirmation': 'replace_generated_dictionaries',
        'expected_sha256': change['expected_sha256'],
    })
    assert saved['ok']
    backup = saved['data']['written'][0]['backup']
    assert backup is None


@pytest.mark.unit
def test_external_change_is_not_overwritten(workspace):
    root, client = workspace
    preview = client.request('/api/dictionary/preview', {})['data']
    destination = root / 'out/dict/png/assets_dict.json'
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_text('external edits')
    result = client.request('/api/dictionary/generate', {
        'confirmation': 'replace_generated_dictionaries',
        'expected_sha256': preview['expected_sha256'],
    })
    assert not result['ok']
    assert destination.read_text() == 'external edits'
    assert not (root / 'out/dict/exportjson/assets_dict.json').exists()


@pytest.mark.integration
def test_symlink_tree_not_followed(workspace, tmp_path):
    root, _ = workspace
    external = tmp_path.parent / f'{tmp_path.name}_out'
    external.mkdir(exist_ok=True)
    (external / 'hidden.png').write_bytes(b'external')
    try:
        (root / 'assets/external_link').symlink_to(external, target_is_directory=True)
    except (OSError, NotImplementedError):
        pytest.skip('Symlinks unsupported')
    docs, summary = collect(root)
    assert 'hidden.png' not in docs['.png']['files'] and summary['files'] == 4
