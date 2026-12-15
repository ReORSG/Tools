"""Validate Formation Studio v7's fixed 13-column CSV contract (not a game rule)."""
from __future__ import annotations

import csv
import io
import re

from .csv_diagnostics import check_header, check_columns
from . import tools_core

MAX_U32 = 4_294_967_295
MAX_ROWS = 100_000
HEADERS = ['ID','Name','Description']+[name for n in range(1,6) for name in (f'GridID{n}','Effect')]
EFFECT_TOKEN = re.compile(r'\A(ATK|DEF|SPD|SKILLRATE|SKILLPOWER)(UP|DOWN)(10|[0-9])\Z')


def normalize_studio_csv(text: str) -> bytes:
    binary = tools_core.selected_binary()
    if binary is None:
        return normalize_formation_csv(text)
    result = tools_core.call('formation.normalize', {
        'csv': text, 'protect_formulas': True, 'require_sequential_ids': True,
    }, binary)
    return result['csv'].encode('utf-8')


def validate_effect(effect: str) -> None:
    if effect == 'NONE': return
    pieces=effect.split('_')
    if len(pieces)!=3 or pieces[0] not in ('BATTLE','CB','BOTH') or pieces[1] not in ('ALL','SLASH','PIERCE','STRIKE','RANGED'):
        raise ValueError('Effectの対象・属性コードが不正です。')
    tokens=pieces[2].split('|')
    if not 1 <= len(tokens) <= 5:
        raise ValueError('Effectの数は1～5種類にしてください。')
    seen=set()
    for token in tokens:
        match=EFFECT_TOKEN.fullmatch(token)
        if not match:raise ValueError(f'Effectの補正コードが不正です: {token}')
        kind=match.group(1)
        if kind in seen:raise ValueError(f'同一種類のEffectを重複指定できません: {kind}')
        seen.add(kind)


def normalize_formation_csv(text: str, *, protect_formulas: bool = True, require_sequential_ids: bool = True) -> bytes:
    """Validate and normalize CSV; only Studio saves add formula protection.

    Public export retains the decoded source display strings, including any
    prefix already written by Studio.
    """
    if not isinstance(text,str) or len(text.encode('utf-8'))>10*1024*1024:
        raise ValueError('CSVの上限は10MiBです。')
    source = csv.reader(io.StringIO(text.lstrip('\ufeff'),newline=''), strict=True)
    try:
        rows = list(source)
    except csv.Error as exc:
        raise ValueError(f'Formation CSV {source.line_num}行目付近: 引用符または区切り文字が不正です（{exc}）。') from exc
    if not rows:
        raise ValueError('Formation CSVは空です。1行目に13列のヘッダーが必要です。')
    check_header(rows[0], HEADERS, 'Formation CSV')
    rows[0] = list(HEADERS)  # Remove empty export padding on canonical save.
    if len(rows) < 2:
        raise ValueError('Formation CSV 2行目: 編成データが1件以上必要です。')
    if len(rows) > MAX_ROWS + 1:
        raise ValueError(f'Formation CSVの編成数は最大{MAX_ROWS}件です（実際: {len(rows)-1}件）。')
    seen=set()
    for line, row in enumerate(rows[1:],2):
        row = check_columns(row, HEADERS, line, 'Formation CSV')
        rows[line - 1] = row
        identifier=row[0]
        if not re.fullmatch(r'(0|[1-9][0-9]*)',identifier) or len(identifier)>10 or int(identifier)>MAX_U32:
            raise ValueError(f'{line}行目のID: 0～{MAX_U32}の半角整数が必要です。実際: {identifier!r}')
        if require_sequential_ids and int(identifier) != line - 1:
            raise ValueError(f'{line}行目のID: 期待 {line-1}（1からの連番）、実際 {identifier!r}')
        if identifier in seen:raise ValueError(f'{line}行目: IDが重複しています。')
        seen.add(identifier)
        for index, max_length, field in ((1,20,'Name'),(2,256,'Description')):
            value=row[index]
            if protect_formulas and re.match(r'^[\s\ufeff]*[=+\-@]', value):
                value = row[index] = "'" + value
            # Check the actual emitted string, including the formula-protection prefix.
            units=len(value.encode('utf-16-le'))//2
            if units > max_length or (index==1 and units==0):
                raise ValueError(f'{line}行目の{field}: 長さは{1 if index==1 else 0}～{max_length}文字（UTF-16単位）が必要です。実際: {units}文字、値: {value[:60]!r}')
        slots=[]
        pairs=[]
        for offset in range(3,13,2):
            slot,effect=row[offset],row[offset+1]
            if not slot and not effect:continue
            if slot not in '123456789' or not effect or len(slot)!=1:
                raise ValueError(f'{line}行目のGridID{(offset-3)//2+1}/Effect: 配置マス1～9と効果コードを対で指定してください。実際: GridID={slot!r}, Effect={effect!r}')
            try:
                validate_effect(effect)
            except ValueError as exc:
                raise ValueError(f'{line}行目の{(offset-3)//2+1}番目のEffect（{effect!r}）: {exc}') from exc
            slots.append(int(slot))
            if effect != 'NONE':
                scope, attribute, raw_tokens = effect.split('_')
                by_kind = {EFFECT_TOKEN.fullmatch(token)[1]: token for token in raw_tokens.split('|') if EFFECT_TOKEN.fullmatch(token)[3] != '0'}
                tokens = [by_kind[key] for key in ('ATK','DEF','SPD','SKILLRATE','SKILLPOWER') if key in by_kind]
                effect = f'{scope}_{attribute}_{"|".join(tokens)}' if tokens else 'NONE'
            pairs.extend((slot, effect))
        if not 1 <= len(slots) <= 5 or len(slots)!=len(set(slots)):
            raise ValueError(f'{line}行目のGridID1～5: 重複のない1～5マスが必要です。実際: {slots}')
        if slots!=sorted(slots):
            raise ValueError(f'{line}行目のGridID1～5: 昇順が必要です。実際: {slots}、期待: {sorted(slots)}')
        row[3:] = pairs + ['']*(10-len(pairs))
    output=io.StringIO(newline='')
    writer=csv.writer(output,lineterminator='\r\n')
    writer.writerows(rows)
    return b'\xef\xbb\xbf'+output.getvalue().encode('utf-8')
