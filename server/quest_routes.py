"""Validate explicit fixed-button and story SID Quest route mappings."""
from __future__ import annotations

from collections.abc import Sequence
import re
from pathlib import Path

from . import scene_logic, tools_core
from .storage import MAX_READ, StorageError, atomic_write, read_bytes, safe_relative, sha256

ROUTE_PATH = 'out/data/quest/quest_routes.json'
SCENE_PATH = 'out/scene/quest/quest_select.json'
MAX_ID = 2**32 - 1
MAX_ROWS = 50_000
MAX_BYTES = 5 * 1024 * 1024
ID_PATTERN = re.compile(r'0|[1-9][0-9]{0,9}')

def classify(ident: int) -> dict | None:
    """Arithmetic candidate only, not evidence that an episode exists."""
    return tools_core.call('quest.route_classify', {'id': ident})


def mapping(rows: object) -> dict[str, int]:
    return tools_core.call('quest.route_mapping', {'rows': rows})


def parse(raw: bytes) -> dict[str, int]:
    try:
        content = raw.decode('utf-8')
    except UnicodeDecodeError as exc:
        raise StorageError('Quest遷移辞書のUTF-8形式が不正です。') from exc
    return tools_core.call('quest.route_parse', {'content': content})


def import_rows(text: object, fmt: object) -> list[list]:
    return tools_core.call('quest.route_import', {'content': text, 'format': fmt})

def scene_buttons(raw: bytes) -> tuple[list[str], list[str]]:
    """Collect exact names, including event-added buttons; never guess actions."""
    # Scene has a different (32 MiB) existing storage limit than Quest.
    if len(raw) > MAX_READ:
        raise StorageError('Sceneの容量が上限を超えています。')
    try:
        unique, ambiguous = scene_logic.call('quest-scene-buttons', raw.removeprefix(b'\xef\xbb\xbf'))
    except ValueError as error:
        raise StorageError(f'Sceneのボタン参照を検証できませんでした: {error}') from error
    return unique, ambiguous


def _scene(root: Path) -> tuple[list[str], list[str], str | None]:
    if not safe_relative(root, SCENE_PATH).exists():
        return [], [], None
    raw = read_bytes(root, SCENE_PATH, MAX_READ)
    buttons, ambiguous = scene_buttons(raw)
    return buttons, ambiguous, sha256(raw)


def _quest_ids(root: Path) -> list[int]:
    folder = safe_relative(root, 'out/quest/.anchor').parent
    if not folder.exists():
        return []
    ids = []
    for path in folder.iterdir():
        if path.is_symlink():
            raise StorageError('Questフォルダーにシンボリックリンクが含まれています。')
        if path.is_file() and path.suffix == '.json' and ID_PATTERN.fullmatch(path.stem) and int(path.stem) <= MAX_ID:
            ids.append(int(path.stem))
            if len(ids) > MAX_ROWS:
                raise StorageError('Quest件数が上限を超えています。')
    return sorted(ids)


def _story_ids(root: Path) -> set[int]:
    directory = 'assets/memorial/page/episode'
    folder = safe_relative(root, directory + '/.anchor').parent
    if not folder.is_dir():
        raise StorageError('ストーリー一覧がありません。')
    playback: dict[int, list[int]] = {}
    for entry in folder.iterdir():
        match = re.fullmatch(r'AdvPlayPage(0|[1-9][0-9]*)-([0-9]+)\.html', entry.name)
        if match is None:
            continue
        if entry.is_symlink():
            raise StorageError('ストーリー一覧にリンクが含まれています。')
        if entry.is_file():
            playback.setdefault(int(match[1]), []).append(int(match[2]))
    pages = ('EpisodeMainPage1.html', 'EpisodeMainPage2.html', 'EpisodeMainPage3.html',
             'EpisodeSubPage1.html', 'EpisodeSubPage2.html', 'EpisodeSubPage3.html',
             'EpisodeZeroPage.html', 'EpisodeReloadedPage.html')
    ids = set()
    seen_episodes = set()
    for page in pages:
        content = read_bytes(root, f'{directory}/{page}', 1024 * 1024).decode('utf-8')
        chapters = tools_core.call('quest.route_story_page', {'file': page, 'content': content})
        for chapter in chapters:
            for episode in chapter['episodes']:
                episode_sid = episode['sid']
                if episode_sid in seen_episodes or episode_sid not in playback:
                    raise StorageError(f'話SID {episode_sid}: 一覧の重複または再生HTMLの不足。')
                seen_episodes.add(episode_sid)
                for section in playback[episode_sid]:
                    # An internal SID appends two decimal digits to the episode SID.
                    sid = episode_sid * 100 + section
                    if section > 99 or sid > MAX_ID or sid in ids:
                        raise StorageError(f'話SID {episode_sid}: 節番号 {section} が範囲外または重複しています。')
                    ids.add(sid)
    return ids


def open_editor(root: Path) -> dict:
    buttons, ambiguous, scene_hash = _scene(root)
    target = safe_relative(root, ROUTE_PATH)
    raw = read_bytes(root, ROUTE_PATH, MAX_BYTES) if target.exists() else None
    routes = parse(raw) if raw is not None else {}
    return {'rows': [[key, ident] for key, ident in routes.items()],
            'sha256': sha256(raw) if raw is not None else None,
            'scene_sha256': scene_hash, 'buttons': buttons, 'ambiguous': ambiguous,
            'quests': tools_core.call('quest.route_classify_batch', {'ids': _quest_ids(root)}),
            'path': ROUTE_PATH}


def check_references(routes: dict[str, int], buttons: list[str], quest_ids: set[int],
                     ambiguous: Sequence[str] = (), story_ids: set[int] | None = None) -> None:
    if not routes:
        return
    rows = []
    for key, ident in routes.items():
        if key.startswith('story/'):
            if key in buttons or key in ambiguous:
                raise StorageError(f'{key}: 固定ボタンとストーリーキーが衝突しています。')
            if key != f'story/{ident}' or story_ids is None or ident not in story_ids or ident not in quest_ids:
                raise StorageError(f'{key}: 実在する節とQuestIDを確認できません。')
        else:
            rows.append((key, ident))
    if not rows:
        return
    candidates = [key for key in buttons if key in routes]
    for key in ambiguous:
        if key in routes:
            candidates.extend((key, key))
    try:
        issues = scene_logic.call('validate-quest-routes', [
            rows, candidates, sorted(quest_ids.intersection(routes.values())),
        ])
    except ValueError as error:
        raise StorageError(f'Quest遷移辞書の参照を検証できませんでした: {error}') from error
    errors = []
    for index, issue in issues:
        key, ident = rows[index]
        if issue == 'button':
            errors.append(f'{key!r}: 実Sceneに一意な同名ボタンがありません。')
        else:
            errors.append(f'{key!r}: Quest {ident}.json がありません。')
    if errors:
        raise StorageError('Quest遷移辞書の参照を確認してください。\n' + '\n'.join(errors))


def validate(root: Path, rows: object, scene_sha256: object) -> dict:
    routes = mapping(rows)
    buttons, ambiguous, current_hash = _scene(root)
    if scene_sha256 != current_hash:
        raise StorageError('Scene原本が変更されました。再読込して対応を確認してください。')
    if routes and current_hash is None:
        raise StorageError(f'{SCENE_PATH} がありません。')
    stories = _story_ids(root) if any(key.startswith('story/') for key in routes) else None
    check_references(routes, buttons, set(_quest_ids(root)), ambiguous, stories)
    for ident in sorted(set(routes.values())):
        path = f'out/quest/{ident}.json'
        try:
            content = read_bytes(root, path, MAX_BYTES).decode('utf-8')
            tools_core.call('quest.serialize_text', {'content': content})
        except (ValueError, OSError) as exc:
            raise StorageError(f'{path}: {exc}') from exc
    if current_hash is not None and sha256(read_bytes(root, SCENE_PATH, MAX_READ)) != current_hash:
        raise StorageError('検証中にScene原本が変更されました。再読込してください。')
    return {'count': len(routes), 'quest_count': len(set(routes.values()))}


def save(root: Path, data: dict) -> dict:
    if set(data) != {'rows', 'expected_sha256', 'scene_sha256', 'confirmed'} or data['confirmed'] is not True:
        raise StorageError('正式なボタンキー・実在Questの対応を確認してください。')
    validate(root, data['rows'], data['scene_sha256'])
    content = tools_core.call('quest.route_encode', {'rows': data['rows']}).encode('utf-8')
    return atomic_write(root, ROUTE_PATH, content, expected_hash=data['expected_sha256'], overwrite=data['expected_sha256'] is not None)
