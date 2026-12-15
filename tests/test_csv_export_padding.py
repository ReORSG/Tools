"""CSV export compatibility: unused spreadsheet columns are not source fields."""
from __future__ import annotations

import csv
import io
from pathlib import Path

import pytest

from server.csv_diagnostics import check_header, check_columns
from server.extra_masters import COLUMNS as EXTRA_COLUMNS, parse_csv as parse_extra, csv_bytes as extra_csv_bytes
from server.character_master import COLUMNS as CHARACTER_COLUMNS, parse_csv as parse_character, _read_skill_ids
from server.formation_csv import HEADERS as FORMATION_COLUMNS, normalize_formation_csv
from server.gacha_tables import load_master as load_gacha_master


def encode(header, rows, padding=12, header_padding=True):
    buffer = io.StringIO(newline='')
    writer = csv.writer(buffer, lineterminator='\n')
    writer.writerow(list(header) + ([''] * padding if header_padding else []))
    for row in rows:
        writer.writerow(list(row) + [''] * padding)
    return buffer.getvalue().encode('utf-8')


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.parametrize('kind', ('skill', 'ability', 'tactics', 'offline_item'))
@pytest.mark.parametrize('padding', (1, 12, 50))
def test_extra_master_accepts_empty_export_padding_and_saves_canonical(kind, padding):
    columns = EXTRA_COLUMNS[kind]
    row = {
        'offline_item': ['5', '回復薬', '説明'],
        'skill': ['1', 'Skill', '', 'ENEMY_ONE_ATTACK', '', '1', '0', '0'],
        'ability': ['1', 'Ability', '', 'SELF_BUFF_ATK', 'ALWAYS', '1', ''],
        'tactics': ['1', 'Tactics', '', '4', 'PARTY_ALL', 'Time', '5', 'BUFF_ATK', '1', '0'],
    }[kind]
    raw = encode(columns, [row], padding=padding)
    parsed = parse_extra(kind, raw)
    assert parsed == [row]
    assert extra_csv_bytes(kind, parsed) == encode(columns, [row], padding=0)
    # Actual file preservation and backup are covered by the API test below.


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.parametrize('kind', ('skill', 'ability', 'tactics', 'offline_item'))
def test_header_without_padding_but_data_rows_padded(kind):
    columns = EXTRA_COLUMNS[kind]
    row = ['1'] + [''] * (len(columns) - 1)
    assert parse_extra(kind, encode(columns, [row], padding=12, header_padding=False)) == [row]


@pytest.mark.unit
@pytest.mark.compatibility
@pytest.mark.parametrize('kind', ('skill', 'ability', 'tactics', 'offline_item'))
def test_padding_with_extra_nonblank_values_remains_an_error(kind):
    columns = EXTRA_COLUMNS[kind]
    row = ['1'] + [''] * (len(columns) - 1)
    header = list(columns) + [''] * (19 - len(columns)) + ['Unexpected']
    with pytest.raises(ValueError, match=r'20列目.*Unexpected'):
        parse_extra(kind, encode(header, [row], padding=0))
    bad_row = row + [''] * (19 - len(columns)) + ['EXTRA']
    with pytest.raises(ValueError, match=r'20列目.*EXTRA'):
        parse_extra(kind, encode(columns, [bad_row], padding=0))


@pytest.mark.unit
@pytest.mark.compatibility
def test_legal_column_with_blank_value_is_not_trimmed():
    expected = ('ID', 'Name', 'Description')
    actual = ['1', 'Label', '', '', '   ']
    assert check_columns(actual, expected, 2, 'Test CSV') == ['1', 'Label', '']


@pytest.mark.unit
@pytest.mark.compatibility
def test_nonempty_extra_in_middle_is_reported_even_if_followed_by_blanks():
    with pytest.raises(ValueError, match=r'5列目.*Unexpected'):
        check_columns(['1', '2', '', '', 'Unexpected', '', ''], ('ID', 'Name', 'Desc'), 2, 'Test CSV')


@pytest.mark.unit
@pytest.mark.compatibility
def test_character_master_export_with_blank_columns():
    row = ['1017', '0', '2', '100', '20', '10', '3', '0', '0', '0', '0', '0', '0', '0']
    assert parse_character(encode(CHARACTER_COLUMNS, [row], padding=12)) == [[int(v) for v in row]]


@pytest.mark.integration
@pytest.mark.compatibility
def test_skill_references_can_read_padded_export(tmp_path):
    row = ['41', '', '', 'ENEMY_ONE_ATTACK', '', '1', '0', '0']
    path = tmp_path / 'out/data/skill/skill_master.csv'
    path.parent.mkdir(parents=True)
    path.write_bytes(encode(EXTRA_COLUMNS['skill'], [row], padding=12))
    assert _read_skill_ids(tmp_path) == {41}


@pytest.mark.integration
@pytest.mark.compatibility
def test_gacha_reference_can_read_padded_character_master(tmp_path):
    row = ['1017', '0', '2', '100', '20', '10', '3', '0', '0', '0', '0', '0', '0', '0']
    path = tmp_path / 'out/data/character/character_master.csv'
    path.parent.mkdir(parents=True)
    path.write_bytes(encode(CHARACTER_COLUMNS, [row], padding=12))
    assert load_gacha_master(tmp_path, path.relative_to(tmp_path).as_posix())['ids'] == [1017]


@pytest.mark.unit
@pytest.mark.compatibility
def test_formation_padded_csv_is_normalized_to_13_columns():
    row = ['1', 'Test', '', '1', 'NONE', '2', 'NONE', '3', 'NONE', '4', 'NONE', '5', 'NONE']
    output = normalize_formation_csv(encode(FORMATION_COLUMNS, [row], padding=12).decode('utf-8'))
    reader = list(csv.reader(io.StringIO(output.decode('utf-8-sig'))))
    assert reader == [list(FORMATION_COLUMNS), row]


@pytest.mark.unit
@pytest.mark.compatibility
def test_header_mismatch_in_canonical_column_remains_error():
    with pytest.raises(ValueError, match=r'4列目.*Unexpected'):
        check_header(['ID', 'Name', 'Description', 'Unexpected'] + [''] * 16,
                     EXTRA_COLUMNS['skill'], 'skill Master CSV')


@pytest.mark.integration
@pytest.mark.compatibility
def test_skill_editor_api_opens_export_and_saves_eight_columns_with_backup(tmp_path):
    from server.native_bridge import NativeBridge

    path = 'out/data/skill/skill_master.csv'
    target = tmp_path / path
    target.parent.mkdir(parents=True)
    original_row = ['41', 'Skill', '説明', 'ENEMY_ONE_ATTACK', '', '1', '0', '0']
    original = encode(EXTRA_COLUMNS['skill'], [original_row], padding=12)
    target.write_bytes(original)
    bridge = NativeBridge(tmp_path)
    try:
        opened = bridge.request('/api/master-csv/open', {'kind': 'skill', 'path': path})
        assert opened['ok'], opened
        assert opened['data']['rows'] == [original_row]
        assert target.read_bytes() == original
        saved = bridge.request('/api/master-csv/save', {
            'kind': 'skill', 'path': path,
            'rows': opened['data']['rows'],
            'expected_sha256': opened['data']['sha256'],
        })
        assert saved['ok'], saved
        reread = list(csv.reader(io.StringIO(target.read_text(encoding='utf-8'))))
        assert reread == [list(EXTRA_COLUMNS['skill']), original_row]
        assert (tmp_path / saved['data']['backup']).read_bytes() == original
    finally:
        bridge._close()
