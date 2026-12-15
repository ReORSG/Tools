"""Identify the ExportJson family before loading its textures."""
from functools import lru_cache
import json
from pathlib import Path

JSON_SIZE_LIMIT = 20_000_000


def classify_document(root: object) -> str:
    if not isinstance(root, dict):
        raise ValueError('ExportJson のルートは辞書である必要があります。')
    from server.scene_logic import call
    return call('classify-exportjson', {
        'armature': isinstance(root.get('armature_data'), list),
        'widget': isinstance(root.get('widgetTree'), dict),
    })


def exportjson_family(path: Path) -> str:
    path = path.expanduser().resolve()
    stat = path.stat()
    return _classify_file(path, stat.st_mtime_ns, stat.st_size)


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


@lru_cache(maxsize=40)
def _classify_file(path: Path, _mtime_ns: int, size: int) -> str:
    if size > JSON_SIZE_LIMIT:
        raise ValueError('ExportJson のファイルサイズが上限を超えています。')
    with path.open('rb') as stream:
        raw = stream.read(JSON_SIZE_LIMIT + 1)
    if len(raw) > JSON_SIZE_LIMIT:
        raise ValueError('ExportJson のファイルサイズが上限を超えています。')
    return classify_document(json.loads(raw.decode('utf-8-sig')))
