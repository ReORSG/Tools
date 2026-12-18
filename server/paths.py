"""Fixed per-tool local filesystem boundaries.

All API paths are suite-relative POSIX paths, e.g. out/quest/100.json.
Paths are validated on the server even if the browser UI already restricts them.
"""
from __future__ import annotations

import os
from collections.abc import Iterable
from functools import lru_cache
from pathlib import Path, PurePosixPath

from .storage import StorageError, MAX_READ, list_files, safe_relative


GENERATED_NAMES = frozenset({'scene_generated', '.scene_generated'})


def is_generated_path(value: object) -> bool:
    return isinstance(value, str) and any(
        part.isascii() and part.lower() in GENERATED_NAMES for part in value.replace('\\', '/').split('/'))


@lru_cache(maxsize=1024)
def scene_asset_path(path: str, *, runtime: bool = False) -> str:
    from . import scene_logic

    try:
        return scene_logic.call('scene-asset-path', {'path': path, 'runtime': runtime})
    except ValueError as error:
        if str(error) == 'Generated':
            raise ValueError('生成素材は使用できません。Scene素材参照変換を実行してください。') from error
        raise ValueError(f'アセットの参照パスが不正です。 {error}') from error


def scene_asset_path_errors(paths: Iterable[str]) -> dict[str, str]:
    from . import scene_logic

    unique = list(dict.fromkeys(paths))
    errors = {}
    # Bound each bridge message even when a draft has thousands of references.
    batch_size = 256
    for start in range(0, len(unique), batch_size):
        batch = unique[start:start + batch_size]
        results = scene_logic.call('scene-asset-path-errors', batch)
        if len(results) != len(batch):
            raise ValueError('素材パスの検証結果の件数が一致しません。')
        errors.update((path, error) for path, error in zip(batch, results) if error is not None)
    return errors


def scene_material_paths(root: Path, paths: list[str]) -> dict[str, dict]:
    from . import scene_logic

    if not paths:
        return {}
    results = scene_logic.call('resolve-scene-material-paths', {'root': str(root / 'assets'), 'paths': paths})
    if len(results) != len(paths):
        raise ValueError('素材パスの照合結果の件数が一致しません。')
    return dict(zip(paths, results))


def scene_preview_material_path(root: Path, path: str) -> str:
    if not path.startswith('assets/'):
        return path
    relative = path.removeprefix('assets/')
    result = scene_material_paths(root, [relative])[relative]
    if 'path' in result:
        return f"assets/{result['path']}"
    if 'error' in result and result.get('authoring_only') is not True:
        raise ValueError(result['error'])
    return path

FORMATION_CSV_PATH = 'out/data/formation/formation.csv'
PREVIOUS_FORMATION_CSV_PATH = 'out/assets/data/formation/formation.csv'
LEGACY_FORMATION_CSV_PATH = 'out/assets/formation/formation.csv'
FORMATION_READ_PATHS = (FORMATION_CSV_PATH, PREVIOUS_FORMATION_CSV_PATH, LEGACY_FORMATION_CSV_PATH)

FIXED_FOLDERS = ('assets', 'out', 'out/data', 'out/data/formation', 'out/dict', 'out/scene', 'out/quest')
READ_FOLDERS = {
    'motion': ('assets',),
    'atlas': ('assets',),
    'viewer': ('assets',),
    'image': ('assets',),
    'audio': ('assets',),
    'font': ('assets',),
    'formation': ('out/data/formation', 'out/assets/data/formation', 'out/assets/formation'),
    'project': ('out',),
    'quest': ('out/quest',),
    'scene': ('out/scene',),
}
WRITE_FOLDERS = {
    'motion': ('out',),
    'formation': ('out/data/formation',),
    'quest': ('out/quest',),
    'scene': ('out/scene',),
}
FONT_EXTENSIONS = frozenset({'.ttf', '.otf', '.ttc'})
EXTENSIONS = {
    'motion': frozenset({'.exportjson', '.json'}),
    'atlas': frozenset({'.plist'}),
    'viewer': frozenset({'.plist', '.exportjson'}),
    'image': frozenset({'.png', '.jpg', '.jpeg', '.webp'}),
    'font': FONT_EXTENSIONS,
    'audio': frozenset({'.wav', '.mp3', '.ogg', '.flac', '.hca'}),
    'formation': frozenset({'.csv'}),
    'project': frozenset({'.json'}),
    'quest': frozenset({'.json'}),
    'scene': frozenset({'.json'}),
}


def prepare_directories(app_dir: Path) -> Path:
    """Create only the declared directories, rejecting symlink substitutions."""
    root = app_dir.resolve(strict=True)
    if not root.is_dir():
        raise StorageError('アプリケーションの配置ディレクトリがありません。')
    for relative in FIXED_FOLDERS:
        current = root
        for part in PurePosixPath(relative).parts:
            current = current / part
            if current.is_symlink():
                raise StorageError(f'固定ディレクトリにシンボリックリンクは使用できません: {relative}')
            if current.exists() and not current.is_dir():
                raise StorageError(f'固定ディレクトリがフォルダーではありません: {relative}')
        current.mkdir(exist_ok=True)
    return root


def checked_path(root: Path, category: str, relative: str, *, writing: bool = False,
                 must_exist: bool = False) -> Path:
    allowed = (WRITE_FOLDERS if writing else READ_FOLDERS).get(category)
    if not allowed:
        raise StorageError('対象ツールが不正です。')
    if not isinstance(relative, str) or not relative:
        raise StorageError('相対パスを指定してください。')
    if category in ('image', 'atlas', 'motion', 'viewer', 'font'):
        if is_generated_path(relative):
            raise StorageError('生成素材は使用できません。Scene素材参照変換を実行してください。')
    if category == 'formation':
        allowed_paths = (FORMATION_CSV_PATH,) if writing else FORMATION_READ_PATHS
        if relative not in allowed_paths:
            raise StorageError(f'編成CSVの保存先は ./{FORMATION_CSV_PATH} に固定されています。旧配置は読み込みのみ可能です。')
    # A segment-boundary match; "out_fake" must not count as "out".
    parts = PurePosixPath(relative).parts
    if writing and tuple(part.casefold() for part in parts[:2]) == ('out', 'assets'):
        raise StorageError('出力先は ./out/ 直下の新配置を指定してください。旧 ./out/assets/ には保存できません。')
    if not any(parts[:len(PurePosixPath(folder).parts)] == PurePosixPath(folder).parts
               and len(parts) > len(PurePosixPath(folder).parts) for folder in allowed):
        scope = ' / '.join('./' + folder + '/' for folder in allowed)
        raise StorageError(f'{category}のファイルは {scope} の範囲内で指定してください。')
    if Path(relative).suffix.lower() not in EXTENSIONS[category]:
        raise StorageError('指定されたツールで扱えない拡張子です。')
    if category == 'project' and not relative.lower().endswith('.bmtproj.json'):
        raise StorageError('モーションプロジェクトは.bmtproj.jsonを指定してください。')
    return safe_relative(root, relative, must_exist=must_exist)


def files_for(root: Path, category: str) -> list[dict]:
    folders = READ_FOLDERS.get(category)
    if not folders:
        raise StorageError('ファイル種類が不正です。')
    if category in ('audio', 'atlas'):
        # Scene plist replacement and audio selection require complete path
        # indices, not the generic 1500-file/depth-limited explorer listing.
        root = root.resolve(strict=True)
        location = safe_relative(root, 'assets/.list_anchor').parent
        files = []
        def walk_error(error: OSError) -> None:
            raise StorageError(f'{category}素材一覧を取得できません: {error}')

        for directory, subdirs, names in os.walk(location, followlinks=False, onerror=walk_error):
            base = Path(directory)
            subdirs[:] = [name for name in subdirs
                          if not name.startswith('.') and not (base / name).is_symlink()
                          and (base / name).resolve() == base / name
                          and name.casefold() not in {'node_modules', '__pycache__', 'venv', 'build', 'dist'}
                          and not is_generated_path(name)]
            for name in names:
                path = base / name
                if name.startswith('.') or path.suffix.lower() not in EXTENSIONS[category] or path.is_symlink():
                    continue
                try:
                    relative = path.relative_to(root).as_posix()
                    source = checked_path(root, category, relative, must_exist=True)
                    size = source.stat().st_size
                    if category == 'atlas' and size > MAX_READ:
                        continue
                    files.append({'path': relative, 'size': size})
                except (OSError, StorageError):
                    continue
        return sorted(files, key=lambda item: (item['path'].casefold(), item['path']))
    files = []
    for folder in folders:
        # Validate every prefix for symlinks before listing existing files.
        location = safe_relative(root, folder + '/.list_anchor').parent
        if not location.is_dir():
            continue
        for record in list_files(location, EXTENSIONS[category]):
            full_path = folder + '/' + record['path']
            if category in ('image', 'atlas', 'motion', 'viewer', 'font') and is_generated_path(full_path):
                continue
            if category == 'formation' and full_path not in FORMATION_READ_PATHS:
                continue
            if category == 'project' and not full_path.lower().endswith('.bmtproj.json'):
                continue
            files.append({'path': full_path, 'size': record['size']})
    return sorted(files, key=lambda x: ((FORMATION_READ_PATHS.index(x['path']) if x['path'] in FORMATION_READ_PATHS else len(FORMATION_READ_PATHS)) if category == 'formation' else 0, x['path'].casefold()))


# The scene material navigator reads directory entries on demand. It must not
# infer subfolders from files_for(), which intentionally truncates at 1,500
# files and omits folders containing no matching source images.
def scene_material_folder(root: Path, directory: str, kind: str) -> dict:
    if kind not in ('image', 'atlas', 'scene_image', 'motion', 'viewer', 'font'):
        raise StorageError('素材の形式が不正です。')
    if not isinstance(directory, str) or len(directory) > 400:
        raise StorageError('素材フォルダーの指定が不正です。')
    if is_generated_path(directory):
        raise StorageError('生成素材フォルダーは使用できません。')
    parts = directory.split('/')
    if (not parts or parts[0] != 'assets' or
            any(part in ('', '.', '..') for part in parts) or
            any('\\' in part or '\x00' in part for part in parts)):
        raise StorageError('素材フォルダーの指定が不正です。')
    # Parent validation includes symlink checks at every path segment.
    location = safe_relative(root, directory + '/.folder_read_anchor').parent
    if not location.is_dir():
        raise StorageError('素材フォルダーが見つかりません。')
    directories = []
    files = []
    extensions = (EXTENSIONS['image'] | EXTENSIONS['atlas']
                  if kind == 'scene_image' else EXTENSIONS[kind])
    try:
        entries = sorted(location.iterdir(), key=lambda item: item.name.casefold())
        for entry in entries:
            if entry.name.startswith('.') or entry.is_symlink() or is_generated_path(entry.name):
                continue
            if entry.is_dir():
                directories.append({'path': directory + '/' + entry.name, 'name': entry.name})
            elif entry.is_file() and entry.suffix.lower() in extensions:
                if entry.stat().st_size <= MAX_READ:
                    files.append({'path': directory + '/' + entry.name, 'name': entry.name})
    except OSError as exc:
        raise StorageError('素材フォルダーを読み取れません。') from exc
    return {'directory': directory, 'directories': directories, 'files': files}
