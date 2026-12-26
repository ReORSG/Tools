"""Decode Scene and motion plist sources."""
from __future__ import annotations

from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any, BinaryIO, NamedTuple
from xml.parsers import expat

MAX_PLIST_BYTES = 20 * 1024 * 1024
BINARY_HEADER = b'bplist00'
MAX_FRAMES = 100_000
MAX_NESTING = 3
RECT_KEYS = ("textureRect", "frame", "rect", "frameRect")


def load(source: BinaryIO):
    return _decode(_read(source, binary='decode-binary-plist', xml='decode-xml-plist'))


class DecodedPlist(NamedTuple):
    document: object
    embedded: bytes | None
    kind: str


def load_atlas_document(source: BinaryIO, *, runtime: bool = False) -> DecodedPlist:
    if runtime:
        return inspect_scene_atlas(source).decoded
    result = _read(source, binary='read-binary-atlas', xml='read-xml-atlas')
    return _atlas_document(result)


class SceneAtlasInspection(NamedTuple):
    decoded: DecodedPlist
    frame_names: list[str]
    page_names: list[str]
    extent: list[int] | None


def inspect_scene_atlas(source: BinaryIO) -> SceneAtlasInspection:
    result = _read(source, binary='check-binary-scene-atlas', xml='check-xml-scene-atlas')
    return SceneAtlasInspection(_atlas_document(result), result.get('frame_names') or [],
                                result.get('page_names') or [], result.get('extent'))


def _atlas_document(result) -> DecodedPlist:
    embedded = result['embedded']
    return DecodedPlist(_decode(result['document']),
                        None if embedded is None else bytes.fromhex(embedded), result['kind'])


def choose_atlas_texture(
    plist_path: Path, metadata: Mapping[str, object], explicit: Path | None, pages: Sequence[str],
    *, runtime: bool = False,
) -> Path:
    if explicit is not None:
        chosen = explicit.expanduser().resolve()
        if not chosen.is_file():
            raise FileNotFoundError(f'テクスチャ画像がありません: {chosen}')
        return chosen

    from server.scene_logic import call
    root = plist_path.parent.resolve()
    result = call('resolve-atlas-texture', {
        'root': str(root),
        'filename': plist_path.name,
        'metadata': {key: metadata[key] if isinstance(metadata[key], str) else None
                     for key in ('realTextureFileName', 'textureFileName')
                     if key in metadata and (runtime or isinstance(metadata[key], str))},
        'pages': list(pages),
        'runtime': runtime,
    })
    if result.get('ambiguous'):
        raise ValueError('候補のテクスチャ画像が複数あります。使用する画像を指定してください。')
    if 'path' in result:
        return root / result['path']
    raise FileNotFoundError('テクスチャ画像がありません。使用する画像を指定してください。')


def particle_texture_file(plist_path: Path, settings: Mapping[str, Any],
                          explicit: Path | None = None, *,
                          observed_files: set[Path] | None = None,
                          scene_assets: Path | None = None) -> Path | None:
    embedded = settings.get('textureImageData')
    if isinstance(embedded, bytes) and embedded:
        return None
    if explicit is not None and explicit.is_file():
        if observed_files is not None:
            observed_files.add(explicit)
        return explicit
    name = settings.get('textureFileName')
    if isinstance(name, str) and name:
        from server.scene_logic import call

        directory = plist_path.parent.resolve()
        root = directory
        request = {'name': name}
        if scene_assets is not None:
            root = scene_assets.resolve()
            request['plist'] = './assets/' + plist_path.resolve().relative_to(root).as_posix()
            request['root'] = str(root)
        relative = call('particle-texture-path', request)
        if relative is None and observed_files is not None:
            del request['root']
            missing = root / call('particle-texture-path', request)
            observed_files.update((missing, missing.parent))
        candidate = (root / relative).resolve() if relative is not None else None
        if candidate is not None and directory in candidate.parents:
            # A missing texture can appear inside an existing nested directory
            # without changing the plist directory's modification time.
            if observed_files is not None:
                observed_files.add(candidate)
            if candidate.is_file():
                return candidate
    raise FileNotFoundError('パーティクル画像がありません (textureFileName / textureImageData)')


def _has_rect(item: Mapping[str, Any]) -> bool:
    """Whether an object describes a sprite's packed rectangle."""
    return (any(key in item for key in RECT_KEYS)
            or ("x" in item and "y" in item and
                (("w" in item and "h" in item) or ("width" in item and "height" in item)))
            or ("position" in item and "size" in item))


def frame_entries(raw_frames: Any) -> tuple[list[tuple[str, Mapping[str, Any]]], list[str], list[str]]:
    """Flatten optional texture-page groups, leaving unknown entries as warnings.

    Nested groups are nonstandard; detection is deliberately limited to dictionary
    children that themselves have coordinate records. This never invents bounds.
    """
    entries: list[tuple[str, Mapping[str, Any]]] = []
    warnings: list[str] = []
    image_names: list[str] = []

    def visit(mapping: Mapping[str, Any], prefix: str, depth: int) -> None:
        if depth > MAX_NESTING:
            warnings.append(f"{prefix}: ネストが深すぎるため省略しました")
            return
        for key, item in mapping.items():
            if len(entries) >= MAX_FRAMES:
                raise ValueError(f"配置情報が多すぎます (上限: {MAX_FRAMES:,} 件)")
            name = f"{prefix}/{key}" if prefix else str(key)
            if (depth == 0 and isinstance(key, str)
                    and key.lower().endswith((".png", ".webp", ".jpg", ".jpeg"))
                    and isinstance(item, Mapping) and not _has_rect(item)):
                # A group named after an atlas page is a plausible image hint;
                # normal sprite names must not be used to guess the atlas image.
                image_names.append(key)
            if not isinstance(item, Mapping):
                warnings.append(f"{name}: スプライトの辞書データではありません")
                continue
            if _has_rect(item):
                entries.append((name, item))
                continue
            nested: Mapping[str, Any] | None = None
            for field in ("frames", "sprites"):
                candidate = item.get(field)
                if isinstance(candidate, Mapping) and any(isinstance(v, Mapping) for v in candidate.values()):
                    nested = candidate
                    break
            if nested is None:
                direct_children = {k: v for k, v in item.items() if isinstance(v, Mapping) and _has_rect(v)}
                if direct_children:
                    nested = direct_children
            if nested is not None:
                visit(nested, name, depth + 1)
            else:
                warnings.append(f"{name}: 配置矩形 (textureRect / frame / rect など) がありません")

    if isinstance(raw_frames, Mapping):
        visit(raw_frames, "", 0)
    elif isinstance(raw_frames, list):
        # plist's array-based frame collections are not the standard cocos2d format.
        if len(raw_frames) > MAX_FRAMES:
            raise ValueError(f"配置情報が多すぎます (上限: {MAX_FRAMES:,} 件)")
        for index, item in enumerate(raw_frames):
            if not isinstance(item, Mapping):
                warnings.append(f"frames[{index}]: スプライトの辞書データではありません")
                continue
            name = str(item.get("filename", item.get("name", f"frame_{index}")))
            if _has_rect(item):
                entries.append((name, item))
            else:
                warnings.append(f"{name}: 配置矩形 (textureRect / frame / rect など) がありません")
    else:
        raise ValueError("frames は辞書または配列である必要があります")
    return entries, warnings, image_names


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
