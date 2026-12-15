"""Decode Scene and motion plist sources."""
from __future__ import annotations

from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import BinaryIO
from xml.parsers import expat

MAX_PLIST_BYTES = 20 * 1024 * 1024
BINARY_HEADER = b'bplist00'


def load(source: BinaryIO):
    return _decode(_read(source, binary='decode-binary-plist', xml='decode-xml-plist'))


def load_atlas_document(source: BinaryIO) -> tuple[object, bytes | None]:
    result = _read(source, binary='read-binary-atlas', xml='read-xml-atlas')
    embedded = result['embedded']
    return _decode(result['document']), None if embedded is None else bytes.fromhex(embedded)


def choose_atlas_texture(
    plist_path: Path, metadata: Mapping[str, object], explicit: Path | None, pages: Sequence[str]
) -> Path:
    if explicit is not None:
        chosen = explicit.expanduser().resolve()
        if not chosen.is_file():
            raise FileNotFoundError(f'テクスチャ画像がありません: {chosen}')
        return chosen

    from server.scene_logic import call
    tiers = call('atlas-texture-candidates', {
        'filename': plist_path.name,
        'metadata': {key: metadata[key] for key in ('realTextureFileName', 'textureFileName')
                     if isinstance(metadata.get(key), str)},
        'pages': list(pages),
    })
    root = plist_path.parent.resolve()
    for tier in tiers:
        matches = set()
        for name in tier:
            path = (root / name).resolve()
            if root in path.parents and path.is_file():
                matches.add(path)
        if len(matches) > 1:
            raise ValueError('候補のテクスチャ画像が複数あります。使用する画像を指定してください。')
        if matches:
            return matches.pop()
    raise FileNotFoundError('テクスチャ画像がありません。使用する画像を指定してください。')


def _read(source: BinaryIO, *, binary: str, xml: str):
    raw = source.read(MAX_PLIST_BYTES + 1)
    if len(raw) > MAX_PLIST_BYTES:
        raise ValueError('plist のファイルサイズが上限を超えています。')
    from server.scene_logic import call
    if raw.startswith(BINARY_HEADER):
        return call(binary, raw)
    return call(xml, _xml_elements(raw))


def _xml_elements(raw: bytes) -> list[tuple[str, str, list[int]]]:
    nodes = []
    stack = []

    def start(tag, _attributes):
        index = len(nodes)
        if stack:
            nodes[stack[-1]][2].append(index)
        nodes.append((tag, [], []))
        stack.append(index)

    def text(value):
        if stack:
            nodes[stack[-1]][1].append(value)

    def reject_entity(*_args):
        raise ValueError('plist の XML に独自のエンティティは指定できません。')

    parser = expat.ParserCreate(namespace_separator='}')
    parser.StartElementHandler = start
    parser.EndElementHandler = lambda _tag: stack.pop()
    parser.CharacterDataHandler = text
    parser.EntityDeclHandler = reject_entity
    parser.ExternalEntityRefHandler = reject_entity
    try:
        parser.Parse(raw, True)
    except expat.ExpatError as error:
        raise ValueError(f'plist の XML を読み取れませんでした。 {error}') from error
    if not nodes or nodes[0][0] != 'plist' or nodes[0][2] != [1]:
        raise ValueError('XML plist には単一のルート値が必要です。')
    # Flat records keep the JSON transport independent of the XML nesting level.
    return [(tag, '' if children else ''.join(parts), children)
            for tag, parts, children in nodes]


def _decode(value):
    if isinstance(value, dict):
        if 'data' in value:
            return bytes.fromhex(value['data'])
        return {key: _decode(item) for key, item in value['object'].items()}
    if isinstance(value, list):
        return [_decode(item) for item in value]
    return value
