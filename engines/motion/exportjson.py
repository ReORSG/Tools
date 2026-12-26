"""Identify the ExportJson family before loading its textures."""
from __future__ import annotations

from collections import OrderedDict
from hashlib import sha256
from pathlib import Path
from threading import Lock

JSON_SIZE_LIMIT = 20_000_000
_FAMILY_CACHE_LIMIT = 40
_FAMILY_CACHE: OrderedDict[bytes, str] = OrderedDict()
_FAMILY_CACHE_LOCK = Lock()
RESOURCE_FOLDERS = frozenset((
    'export', 'exportjson', 'json', 'armature', 'armatures', 'animation', 'animations',
    'res', 'resources', 'texture', 'textures', 'atlas', 'atlases', 'image', 'images',
    'sprites', 'assets',
))
_ASCII_LOWER = str.maketrans('ABCDEFGHIJKLMNOPQRSTUVWXYZ', 'abcdefghijklmnopqrstuvwxyz')


def exportjson_family(path: Path) -> str:
    from server.scene_logic import call

    source = _read_exportjson(path.expanduser().resolve(), None)
    digest = sha256(source).digest()
    with _FAMILY_CACHE_LOCK:
        if digest in _FAMILY_CACHE:
            _FAMILY_CACHE.move_to_end(digest)
            return _FAMILY_CACHE[digest]
    family = call('read-exportjson-kind', source)
    with _FAMILY_CACHE_LOCK:
        _FAMILY_CACHE[digest] = family
        _FAMILY_CACHE.move_to_end(digest)
        if len(_FAMILY_CACHE) > _FAMILY_CACHE_LIMIT:
            _FAMILY_CACHE.popitem(last=False)
    return family


def ambiguous_sprite_names(pages: list[list[str]]) -> set[str]:
    return sprite_ambiguities(pages)[0]


def sprite_ambiguities(pages: list[list[str]]) -> tuple[set[str], list[set[str]]]:
    if not pages:
        return set(), []
    from server.scene_logic import call
    result = call('ambiguous-animation-sprites', [
        [f'{name}.png' for name in page if name] for page in pages
    ])
    return set(result['overall']), [set(names) for names in result['pages']]


def resolve_dependencies(
    base: Path, references: list[str], allowed_root: Path | None = None,
    warnings: list[str] | None = None,
    ambiguous: set[str] | None = None,
    *,
    search_dirs: set[Path] | None = None,
    runtime: bool = False,
) -> list[Path | None]:
    if not references:
        return []
    base = base.resolve()
    use_peers = base.name.casefold() in RESOURCE_FOLDERS
    root = allowed_root.resolve() if allowed_root is not None else (base.parent if use_peers else base)
    if not base.is_relative_to(root):
        return [None] * len(references)
    folders = [base, *_child_folders(base)]
    if use_peers and base != root:
        folders.extend([base.parent, *_child_folders(base.parent)])
    folders = list(dict.fromkeys(folders))
    paths = {}
    directory_cache = {}
    normalized = []
    for reference in references:
        clean = reference.strip().replace('\\', '/')
        rel = Path(clean)
        if not clean or rel.is_absolute() or rel.drive or '..' in rel.parts or not rel.name:
            normalized.append(None)
            continue
        normalized.append(clean)
        for folder in folders:
            for fragment in dict.fromkeys((rel, Path(rel.name))):
                _collect_matches(folder, fragment, root, directory_cache, paths)

    from server.scene_logic import call
    virtual_base = (Path('workspace/root') / base.relative_to(root) / '__source__.ExportJson').as_posix()
    results = call('resolve-animation-dependencies', {
        'base': './assets/' + virtual_base,
        'paths': ['./assets/' + path for path in paths],
        'references': normalized,
        'runtime': runtime,
    })
    if search_dirs is not None:
        search_dirs.update(folders)
        search_dirs.update(path for path in directory_cache if path.is_dir())
    resolved = []
    for reference, result in zip(references, results):
        if result.get('error') == 'AmbiguousDependency':
            message = f'参照ファイル: ExportJson の参照先が一意ではありません。 {reference}'
            if warnings is not None:
                warnings.append(message)
            elif ambiguous is None:
                raise ValueError(message)
            if ambiguous is not None:
                ambiguous.add(reference)
        resolved.append(paths.get(result.get('path')))
    return resolved


def _child_folders(folder: Path) -> list[Path]:
    try:
        return sorted((path for path in folder.iterdir() if path.is_dir() and not path.is_symlink()),
                      key=lambda path: path.name.casefold())[:128]
    except OSError:
        return []


def _collect_matches(folder, fragment, root, directory_cache, paths):
    requested = folder / fragment
    parent = requested.parent.resolve()
    if not parent.is_relative_to(folder) or not parent.is_relative_to(root):
        return
    if parent not in directory_cache:
        entries = {}
        try:
            for path in parent.iterdir():
                if path.is_file():
                    entries.setdefault(path.name.translate(_ASCII_LOWER), []).append(path)
        except OSError:
            pass
        directory_cache[parent] = entries
    for candidate in directory_cache[parent].get(requested.name.translate(_ASCII_LOWER), ()):
        target = candidate.resolve()
        if target.is_relative_to(folder) and target.is_relative_to(root):
            lexical = requested.with_name(candidate.name).relative_to(root)
            paths[(Path('workspace/root') / lexical).as_posix()] = target


def read_exportjson_document(path: Path, size: int | None = None, *,
                             limit: int = JSON_SIZE_LIMIT, expected_digest: str | None = None):
    from server.scene_logic import call
    source = _read_exportjson(path, size, limit=min(limit, JSON_SIZE_LIMIT))
    if expected_digest is not None and sha256(source).hexdigest() != expected_digest:
        raise ValueError('読み込み中に ExportJson が変更されました。')
    return call('read-exportjson', source)


def read_classified_exportjson(path: Path, *, expected_digest: str | None = None):
    from server.scene_logic import call
    source = _read_exportjson(path, None)
    if expected_digest is not None and sha256(source).hexdigest() != expected_digest:
        raise ValueError('読み込み中に ExportJson が変更されました。')
    parsed = call('read-classified-exportjson', source)
    return parsed['family'], parsed['document']


def read_exportjson_references(path: Path) -> list[str]:
    from server.scene_logic import call
    return call('read-exportjson-references', _read_exportjson(path, None))


def read_runtime_exportjson_references(path: Path) -> list[str]:
    from engines.json_encoding import compact_json_bytes
    from server.scene_logic import call

    payload = b'\n'.join((compact_json_bytes(path.name), _read_exportjson(path, None)))
    return call('read-runtime-exportjson-references', payload)


def read_motion_exportjson(path: Path, limit: int):
    from server.scene_logic import call
    return call('read-motion-exportjson', _read_exportjson(path, None, limit=limit))


def _read_exportjson(path: Path, size: int | None, *, limit: int = JSON_SIZE_LIMIT) -> bytes:
    if size is None:
        size = path.stat().st_size
    if size > limit:
        raise ValueError('ExportJson のファイルサイズが上限を超えています。')
    with path.open('rb') as stream:
        raw = stream.read(limit + 1)
    if len(raw) > limit:
        raise ValueError('ExportJson のファイルサイズが上限を超えています。')
    return raw
