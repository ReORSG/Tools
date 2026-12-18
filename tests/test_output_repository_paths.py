"""Output repository layout: masters and formations are written only to their canonical roots."""
from __future__ import annotations

import pytest

from server.character_master import (
    DEFAULT_PATH as CHARACTER_PATH, csv_bytes as character_csv,
    open_master as open_character, save_master as save_character,
)
from server.extra_masters import (
    DEFAULTS as MASTER_PATHS, csv_bytes as master_csv,
    open_master as open_extra, save_master as save_extra,
)
from server.native_bridge import NativeBridge
from server.paths import FORMATION_CSV_PATH, PREVIOUS_FORMATION_CSV_PATH, LEGACY_FORMATION_CSV_PATH

VALID_MASTERS = {
    'skill': ['11','技能','説明','ENEMY_ONE_ATTACK','','1','0','0'],
    'ability': ['21','能力','説明','SELF_BUFF_ATK','ALWAYS','1',''],
    'tactics': ['31','戦術','説明','4','PARTY_ALL','Time','5','BUFF_ATK','1','0'],
}
CHARACTER = [1001, 0, 9, 120, 20, 10, 0, 11, 0, 0, 0, 0, 0, 0]
FORMATION = ('ID,Name,Description,GridID1,Effect,GridID2,Effect,GridID3,Effect,GridID4,Effect,GridID5,Effect\n'
             '1,先頭,,1,NONE,2,NONE,3,NONE,4,NONE,5,NONE\n')


@pytest.mark.integration
@pytest.mark.compatibility
@pytest.mark.parametrize('kind', ('skill','ability','tactics'))
def test_old_master_can_be_read_but_only_new_location_can_be_saved(tmp_path, kind):
    old = f'assets/data/{kind}/{kind}_master.csv'
    new = MASTER_PATHS[kind]
    assert new == f'out/data/{kind}/{kind}_master.csv'
    source = master_csv(kind, [VALID_MASTERS[kind]])
    target = tmp_path / old
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(source)
    opened = open_extra(tmp_path, kind, old)
    assert opened['rows'] == [VALID_MASTERS[kind]]
    with pytest.raises(ValueError, match='読み込み専用'):
        save_extra(tmp_path, kind, {'path':old,'rows':opened['rows'],'expected_sha256':opened['sha256']})
    assert target.read_bytes() == source
    result = save_extra(tmp_path, kind, {'path':new,'rows':opened['rows'],'expected_sha256':None})
    assert result['path'] == new
    assert (tmp_path/new).read_bytes() == source
    assert target.read_bytes() == source


@pytest.mark.integration
@pytest.mark.compatibility
def test_character_master_can_be_imported_without_touching_old_csv(tmp_path):
    skill = tmp_path / MASTER_PATHS['skill']
    skill.parent.mkdir(parents=True, exist_ok=True)
    skill.write_bytes(master_csv('skill',[VALID_MASTERS['skill']]))
    old = 'assets/data/character/character_master.csv'
    target = tmp_path / old
    target.parent.mkdir(parents=True,exist_ok=True)
    original = character_csv([CHARACTER])
    target.write_bytes(original)
    opened = open_character(tmp_path, old)
    with pytest.raises(ValueError, match='読み込み専用'):
        save_character(tmp_path,{'path':old,'rows':opened['rows'],'expected_sha256':opened['sha256']})
    result = save_character(tmp_path,{'path':CHARACTER_PATH,'rows':opened['rows'],'expected_sha256':None})
    assert result['path'] == CHARACTER_PATH == 'out/data/character/character_master.csv'
    assert (tmp_path/CHARACTER_PATH).read_bytes() == original
    assert target.read_bytes() == original


@pytest.mark.integration
@pytest.mark.compatibility
def test_formation_repository_location_and_legacy_import_only(tmp_path):
    native = NativeBridge(tmp_path)
    try:
        assert FORMATION_CSV_PATH == 'out/data/formation/formation.csv'
        assert (tmp_path / 'out/data/formation').is_dir()
        assert not (tmp_path / 'out/assets').exists()
        sources = {}
        for old_path in (PREVIOUS_FORMATION_CSV_PATH, LEGACY_FORMATION_CSV_PATH):
            source = tmp_path / old_path
            source.parent.mkdir(parents=True, exist_ok=True)
            source.write_text(FORMATION, encoding='utf-8')
            sources[source] = source.read_bytes()
            opened = native.request('/api/document/open', {'tool': 'formation', 'path': old_path})
            assert opened['ok'], opened
            rejected = native.request('/api/document/save', {'tool': 'formation', 'path': old_path, 'csv': opened['data']['csv']})
            assert not rejected['ok']
            assert source.read_bytes() == sources[source]
        saved = native.request('/api/document/save', {'tool': 'formation', 'path': FORMATION_CSV_PATH, 'csv': opened['data']['csv']})
        assert saved['ok'], saved
        assert (tmp_path / FORMATION_CSV_PATH).read_bytes().startswith(b'\xef\xbb\xbf')
        assert all(source.read_bytes() == original for source, original in sources.items())
        listed = [f['path'] for f in native.request('/api/files?kind=formation')['data']['files']]
        assert listed == [FORMATION_CSV_PATH, PREVIOUS_FORMATION_CSV_PATH, LEGACY_FORMATION_CSV_PATH]
    finally:
        native._close()
