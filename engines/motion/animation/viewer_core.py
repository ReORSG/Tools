#!/usr/bin/env python3
"""Cocos Studio 1.x/2.x parsers, pose evaluation and image rendering.

UI code is intentionally excluded; the native suite owns all rendering controls.
Cocos coordinate Y points upward; Pillow image Y points downward.
"""

from __future__ import annotations

import argparse
import io
import zlib
import math
import plistlib
import re
import sys
import time
from dataclasses import dataclass, field, replace
from pathlib import Path
from typing import Any, Mapping, Optional, Sequence

from PIL import Image, UnidentifiedImageError

from ..exportjson import (ambiguous_sprite_names, classify_document,
                          read_exportjson_document, resolve_dependencies, sprite_ambiguities)
from ..plist import load as load_plist
from ..plist import choose_atlas_texture, load_atlas_document


APP_TITLE = "PLIST / ExportJson テクスチャビューアー"
WINDOW_SIZE = "1280x820"
MIN_ZOOM = 0.05
MAX_ZOOM = 8.0
MAX_DISPLAY_SIDE = 8192
MAX_TEXTURE_PIXELS = 40_000_000
MAX_FRAMES = 100_000
MAX_NESTING = 3
RECT_KEYS = ("textureRect", "frame", "rect", "frameRect")
PREVIEW_SIDE = 320
ZOOM_STEP = 1.25
HIT_TOLERANCE = 0.0
OVERLAY_COLOR = "#00d8ff"
SELECTED_COLOR = "#ffb000"
NUMBER_PATTERN = re.compile(r"[-+]?(?:\d+(?:\.\d*)?|\.\d+)")


def _pillow_constant(group: str, name: str, image_module: Any = Image) -> Any:
    """Use Pillow 9.1+ enums, with fallback for previous versions."""
    enum_group = getattr(image_module, group, None)
    return getattr(enum_group if enum_group is not None else image_module, name)


RESAMPLE_NEAREST = _pillow_constant("Resampling", "NEAREST")


@dataclass(frozen=True)
class Frame:
    name: str
    x: int
    y: int
    width: int                # Size after restoring the 90-degree rotation.
    height: int
    source_width: int         # Original, untrimmed sprite size.
    source_height: int
    trim_x: int               # Location in the untrimmed sprite (top-left origin).
    trim_y: int
    rotated: bool
    restoration: Optional[tuple[tuple[int, int], list]] = field(default=None, compare=False, repr=False)

    @property
    def packed_width(self) -> int:
        return self.height if self.rotated else self.width

    @property
    def packed_height(self) -> int:
        return self.width if self.rotated else self.height

    @property
    def packed_box(self) -> tuple[int, int, int, int]:
        return self.x, self.y, self.x + self.packed_width, self.y + self.packed_height


@dataclass(frozen=True)
class Atlas:
    plist_path: Path
    texture_path: Path
    frames: tuple[Frame, ...]
    image: Image.Image
    warnings: tuple[str, ...] = ()


@dataclass(frozen=True)
class AtlasGeometry:
    parsed: tuple[tuple[str, Frame | Exception], ...]
    warnings: tuple[str, ...]
    page_names: tuple[str, ...]


def _as_int(value: Any, field: str) -> int:
    if isinstance(value, bool):
        raise ValueError(f"{field}: 数値が必要です")
    try:
        number = float(value)
    except (TypeError, ValueError, OverflowError) as exc:
        raise ValueError(f"{field}: 数値に変換できません: {value!r}") from exc
    if not number.is_integer() or not (-2**31 <= number < 2**31):
        raise ValueError(f"{field}: 有効な整数ではありません: {value!r}")
    return int(number)


def _as_real(value: Any, field: str) -> float:
    if isinstance(value, bool):
        raise ValueError(f"{field}: 数値が必要です")
    try:
        number = float(value)
    except (TypeError, ValueError, OverflowError) as exc:
        raise ValueError(f"{field}: 数値に変換できません") from exc
    if not math.isfinite(number) or not (-2**31 <= number < 2**31):
        raise ValueError(f"{field}: 数値が有効範囲外です")
    return number


def _numbers(value: Any, expected: int, field: str, allow_float: bool = False) -> tuple[Any, ...]:
    if isinstance(value, str):
        # Only characters used by plist's CGRect/CGPoint representation are allowed.
        if re.sub(NUMBER_PATTERN, "", value).strip(" {}(),\t\r\n"):
            raise ValueError(f"{field}: 座標の形式が不正です: {value!r}")
        parts: Sequence[Any] = NUMBER_PATTERN.findall(value)
    elif isinstance(value, (tuple, list)):
        def flatten(sequence: Sequence[Any]) -> list[Any]:
            result: list[Any] = []
            for item in sequence:
                if isinstance(item, (tuple, list)):
                    result.extend(flatten(item))
                else:
                    result.append(item)
            return result
        parts = flatten(value)
    else:
        raise ValueError(f"{field}: 文字列または配列が必要です")
    if len(parts) != expected:
        raise ValueError(f"{field}: {expected} 個の数値が必要です: {value!r}")
    parse_number = _as_real if allow_float else _as_int
    return tuple(parse_number(item, field) for item in parts)


def _pair(value: Any, field: str) -> tuple[int, int]:
    if isinstance(value, Mapping):
        if "w" in value and "h" in value:
            return _as_int(value["w"], field), _as_int(value["h"], field)
        if "width" in value and "height" in value:
            return _as_int(value["width"], field), _as_int(value["height"], field)
        if "x" in value and "y" in value:
            return _as_int(value["x"], field), _as_int(value["y"], field)
        raise ValueError(f"{field}: 未対応の辞書形式です")
    x, y = _numbers(value, 2, field)
    return x, y


def _offset_pair(value: Any, field: str) -> tuple[float, float]:
    if isinstance(value, Mapping):
        return _as_real(value.get("x"), field), _as_real(value.get("y"), field)
    x, y = _numbers(value, 2, field, allow_float=True)
    return x, y


def _rect(value: Any, field: str) -> tuple[int, int, int, int]:
    if isinstance(value, Mapping):
        if "x" not in value or "y" not in value:
            raise ValueError(f"{field}: x/y がありません")
        width_key = "w" if "w" in value else "width"
        height_key = "h" if "h" in value else "height"
        return (
            _as_int(value["x"], field), _as_int(value["y"], field),
            _as_int(value[width_key], field), _as_int(value[height_key], field),
        )
    x, y, w, h = _numbers(value, 4, field)
    return x, y, w, h


def _bool(value: Any, field: str) -> bool:
    if isinstance(value, bool):
        return value
    if value in (0, 1):
        return bool(value)
    if isinstance(value, str) and value.lower() in ("true", "false"):
        return value.lower() == "true"
    raise ValueError(f"{field}: 真偽値が必要です")


def _frame_request(name: str, item: Mapping[str, Any]) -> dict:
    """Parse common cocos2d/TexturePacker rectangle-based frame variants."""
    rect_key = next((key for key in RECT_KEYS if key in item), None)
    if rect_key is not None:
        x, y, rect_width, rect_height = _rect(item[rect_key], f"{name}.{rect_key}")
    elif all(key in item for key in ("x", "y")) and (
        all(key in item for key in ("w", "h"))
        or all(key in item for key in ("width", "height"))
    ):
        rect_key = "xywh"
        x, y, rect_width, rect_height = _rect(item, f"{name}.xywh")
    elif "position" in item and "size" in item:
        rect_key = "position+size"
        x, y = _pair(item["position"], f"{name}.position")
        rect_width, rect_height = _pair(item["size"], f"{name}.size")
    else:
        raise ValueError(f"{name}: 配置矩形 (textureRect / frame / rect など) がありません")

    rotated = _bool(item.get("textureRotated", item.get("rotated", False)), f"{name}.rotated")
    # frameRect is usually the packed (already rotated) bounding box.
    default_trimmed = (rect_height, rect_width) if rect_key == "frameRect" and rotated else (rect_width, rect_height)
    trimmed_width, trimmed_height = _pair(
        item.get("spriteSize", default_trimmed), f"{name}.spriteSize"
    )
    # Cocos SpriteFrameCache plist format 0 stores the untrimmed size in
    # originalWidth/originalHeight.  Do not use the packed width/height as the
    # source size: doing so loses the transparent margins required for pivot
    # positioning and makes every trimmed component drift away from its bone.
    if "spriteSourceSize" in item:
        source_width, source_height = _pair(item["spriteSourceSize"], f"{name}.spriteSourceSize")
    elif "sourceSize" in item:
        source_width, source_height = _pair(item["sourceSize"], f"{name}.sourceSize")
    elif "originalWidth" in item and "originalHeight" in item:
        # Older Cocos implementations use abs(originalWidth/Height).
        source_width = abs(_as_int(item["originalWidth"], f"{name}.originalWidth"))
        source_height = abs(_as_int(item["originalHeight"], f"{name}.originalHeight"))
    else:
        source_width, source_height = trimmed_width, trimmed_height

    expected_rect = (trimmed_height, trimmed_width) if rect_key == "frameRect" and rotated else (trimmed_width, trimmed_height)
    if (rect_width, rect_height) != expected_rect:
        raise ValueError(f"{name}: 配置矩形と spriteSize の寸法が一致しません")
    request = {
        "frame": [x, y, trimmed_width, trimmed_height], "rotated": rotated,
        "spriteSize": [trimmed_width, trimmed_height],
        "sourceSize": [source_width, source_height],
    }
    color_rect = next((key for key in ("spriteColorRect", "sourceColorRect", "sourceRect") if key in item), None)
    if color_rect is not None:
        request["cornerOffset"] = _rect(item[color_rect], f"{name}.{color_rect}")[:2]
    elif "cornerOffset" in item:
        request["cornerOffset"] = _pair(item["cornerOffset"], f"{name}.cornerOffset")
    elif "spriteOffset" in item or "offset" in item:
        request["offset"] = _offset_pair(item.get("spriteOffset", item.get("offset")), f"{name}.offset")
    else:
        request["offset"] = [_as_real(item.get("offsetX", 0), f"{name}.offsetX"),
                             _as_real(item.get("offsetY", 0), f"{name}.offsetY")]
    return request


def parse_frames(entries):
    from server import scene_logic

    batch_size = 1024
    for start in range(0, len(entries), batch_size):
        batch = []
        for name, item in entries[start:start + batch_size]:
            try:
                request = _frame_request(name, item)
            except (ValueError, TypeError, KeyError) as error:
                request = error
            batch.append((name, request))
        requests = [request for _, request in batch if not isinstance(request, Exception)]
        results = []
        if requests:
            results = scene_logic.call("atlas-frame-geometry", requests)
            if len(results) != len(requests):
                raise ValueError("SceneLogic returned an incomplete atlas frame batch")
        evaluated = iter(results)
        for name, request in batch:
            if isinstance(request, Exception):
                yield name, request
                continue
            result = next(evaluated)
            if "error" in result:
                yield name, ValueError(f"{name}: 配置矩形またはトリミング領域が不正です")
            else:
                yield name, Frame(name, *result["frame"])


def parse_frame(name: str, item: Mapping[str, Any]) -> Frame:
    _, frame = next(parse_frames([(name, item)]))
    if isinstance(frame, Exception):
        raise frame
    return frame


def _relative_texture_path(plist_path: Path, filename: str) -> Optional[Path]:
    """Restrict untrusted metadata paths to the plist's directory tree."""
    if not filename or "\\" in filename:
        return None
    candidate_name = Path(filename)
    if candidate_name.is_absolute():
        return None
    root = plist_path.parent.resolve()
    candidate = (root / candidate_name).resolve()
    if candidate != root and root in candidate.parents and candidate.is_file():
        return candidate
    return None


def _has_rect(item: Mapping[str, Any]) -> bool:
    """Whether an object describes a sprite's packed rectangle."""
    return (any(key in item for key in RECT_KEYS)
            or ("x" in item and "y" in item and
                (("w" in item and "h" in item) or ("width" in item and "height" in item)))
            or ("position" in item and "size" in item))


def _frame_entries(raw_frames: Any) -> tuple[list[tuple[str, Mapping[str, Any]]], list[str], list[str]]:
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
            nested: Optional[Mapping[str, Any]] = None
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


def _decode_atlas_image(value: bytes) -> Image.Image:
    if len(value) > PARTICLE_EMBEDDED_MAX_BYTES:
        raise ValueError("埋め込み画像が大きすぎます")
    if value[:2] == b"\x1f\x8b":
        inflater = zlib.decompressobj(16 + zlib.MAX_WBITS)
        value = inflater.decompress(value, PARTICLE_EMBEDDED_MAX_BYTES + 1)
        if not inflater.eof or len(value) > PARTICLE_EMBEDDED_MAX_BYTES:
            raise ValueError("展開後の画像が大きすぎます")
    with Image.open(io.BytesIO(value)) as decoded:
        if decoded.width * decoded.height > MAX_TEXTURE_PIXELS:
            raise ValueError("埋め込み画像の画素数が上限を超えています")
        return decoded.convert("RGBA")


def prepare_atlas_geometry(raw_frames: Any) -> AtlasGeometry:
    entries, warnings, page_names = _frame_entries(raw_frames)
    return AtlasGeometry(tuple(parse_frames(entries)), tuple(warnings), tuple(page_names))


def load_atlas(
    plist_path: Path, image_path: Optional[Path] = None, *, decoded: Optional[tuple[object, bytes | None]] = None,
    observed_files: Optional[set[Path]] = None,
    geometry: Optional[AtlasGeometry] = None,
) -> Atlas:
    plist_path = plist_path.expanduser().resolve()
    if decoded is None:
        with plist_path.open("rb") as source:
            decoded = load_atlas_document(source)
    root, embedded_bytes = decoded
    if not isinstance(root, dict) or "frames" not in root:
        if classify_plist(root) == 'particle':
            # The viewer presents a standalone emitter's texture. Particle motion
            # requires an ExportJson, but its embedded pixel data is still useful.
            effect = load_particle_definition(plist_path, root, image_path, observed_files=observed_files)
            texture_path = plist_path if effect.texture_source == 'embedded' else effect.texture_path
            if texture_path is None:
                raise FileNotFoundError('パーティクル画像の参照先が見つかりません')
            return Atlas(plist_path, texture_path, (), effect.image,
                         ('パーティクル設定 plist：画像のみ表示します。アニメーションは ExportJson から確認してください',))
        raise ValueError("frames キーを持つスプライトアトラス形式の plist が必要です")
    raw_frames = root["frames"]
    metadata = root.get("metadata", {})
    if not isinstance(metadata, dict):
        raise ValueError("metadata は辞書である必要があります")
    if geometry is None:
        entries, warnings, image_names = _frame_entries(raw_frames)
    else:
        warnings = list(geometry.warnings)
        image_names = geometry.page_names
    # Embedded pixels take priority over a coincidentally matching external PNG.
    image = _decode_atlas_image(embedded_bytes) if embedded_bytes is not None else None
    if image is not None:
        texture_path = plist_path
    else:
        texture_path = choose_atlas_texture(plist_path, metadata, image_path, image_names)
        if observed_files is not None:
            observed_files.add(texture_path)
        with Image.open(texture_path) as source:
            width, height = source.size
            if width * height > MAX_TEXTURE_PIXELS:
                raise ValueError(f"画像の画素数が上限を超えています ({MAX_TEXTURE_PIXELS:,} pixels)")
            image = source.convert("RGBA")
    from server.scene_atlas import restoration_plans

    parsed: list[Frame] = []
    for _, frame in geometry.parsed if geometry is not None else parse_frames(entries):
        if isinstance(frame, Exception):
            warnings.append(str(frame))
        else:
            parsed.append(frame)
    frames = []
    for frame, result in zip(parsed, restoration_plans(image.size, parsed)):
        if 'error' in result:
            error = result['error']
            if error == 'Invalid packed atlas bounds':
                error = '参照領域がテクスチャの範囲を超えています'
            warnings.append(f"{frame.name}: {error}")
        else:
            frames.append(replace(frame, restoration=(image.size, result['plan'])))
    if not frames:
        warnings.append("有効なスプライト配置情報はありません。テクスチャ画像のみ表示します")
    return Atlas(plist_path, texture_path,
                 tuple(sorted(frames, key=lambda f: f.name.casefold())),
                 image, tuple(warnings))


def extract_sprite(image: Image.Image, frame: Frame, packed_rotation: str = "cw") -> Image.Image:
    from server.scene_atlas import restore_sprite

    return restore_sprite(image, frame, packed_rotation)


# ---------------------------------------------------------------------------
# Cocos Studio 1.x ExportJson armature viewer
# ---------------------------------------------------------------------------
import bisect
from PIL import ImageDraw, ImageChops

ARMATURE_BONE_LIMIT = 2048
MOVEMENT_FRAME_LIMIT = 50000
RENDER_PIXEL_LIMIT = 8_000_000
APP_FPS_DEFAULT = 60
APP_FPS_MIN = 1
APP_FPS_MAX = 120
CANVAS_PADDING = 32
MIN_CANVAS_ZOOM = 0.04
MAX_CANVAS_ZOOM = 5.0
CORNERS_COLOR = (255, 180, 75, 240)
MISSING_COLOR = (237, 154, 70, 220)
SELECTION_COLOR = (69, 227, 255, 255)
IMAGE_TRANSFORM_AFFINE = _pillow_constant("Transform", "AFFINE")
RESAMPLE_BICUBIC = _pillow_constant("Resampling", "BICUBIC")

# The left and right exports can contain entirely different armatures and
# atlas pages. They must be switched as data sets, not by flipping pixels.
SIDE_PATTERN = re.compile(r"^(?P<prefix>.+)_(?P<side>[lr])(?:\(\d+\))?$", re.IGNORECASE)


def export_orientation(path: Path) -> Optional[str]:
    match = SIDE_PATTERN.fullmatch(path.stem)
    return match.group('side').lower() if match else None


def find_other_orientation_export(path: Path) -> Optional[Path]:
    """Find a corresponding ExportJson based on its _l/_r file name.

    A numeric suffix such as ``(1)`` is allowed, but arbitrary files are not.
    """
    match = SIDE_PATTERN.fullmatch(path.stem)
    if match is None:
        return None
    other = 'r' if match.group('side').lower() == 'l' else 'l'
    counterpart_stem = (match.group('prefix') + '_' + other).casefold()
    candidates = []
    for candidate in path.parent.iterdir():
        if not candidate.is_file() or candidate.suffix.casefold() not in ('.exportjson', '.json'):
            continue
        alt = SIDE_PATTERN.fullmatch(candidate.stem)
        if alt is not None and (alt.group('prefix') + '_' + alt.group('side')).casefold() == counterpart_stem:
            candidates.append(candidate)
    # Prefer the exact file rather than a numbered duplicate.
    return min(candidates, key=lambda c: (c.stem.casefold() != counterpart_stem, len(c.name), c.name.casefold())) if candidates else None



def _numeric(obj: Mapping[str, Any], key: str, default: float = 0.0) -> float:
    return _as_real(obj.get(key, default), key)


@dataclass(frozen=True)
class TextureDef:
    name: str
    width: int
    height: int
    pivot_x: float
    pivot_y: float
    plist: Optional[str] = None


@dataclass(frozen=True)
class DisplayDef:
    name: str
    kind: int
    skin: Mapping[str, Any]
    plist: Optional[str] = None


@dataclass(frozen=True)
class ParticleDef:
    plist_path: Path
    settings: Mapping[str, Any]
    image: Image.Image
    texture_source: str = 'external'
    texture_path: Optional[Path] = None


@dataclass(frozen=True)
class BoneDef:
    name: str
    parent: str
    rest: Mapping[str, Any]
    z: float
    display_index: int
    displays: tuple[DisplayDef, ...]


@dataclass(frozen=True)
class MovementDef:
    name: str
    duration: int
    loop: bool
    timelines: Mapping[str, tuple[Mapping[str, Any], ...]]


@dataclass
class ArmatureModel:
    json_path: Path
    name: str
    bones: tuple[BoneDef, ...]
    textures: dict[str, TextureDef]
    movements: tuple[MovementDef, ...]
    sprites: dict[str, Image.Image]
    warnings: list[str]
    config_plists: tuple[str, ...]
    config_images: tuple[str, ...]
    loaded_plists: tuple[Path, ...] = ()
    loaded_images: tuple[Path, ...] = ()
    particle_effects: dict[str, ParticleDef] = field(default_factory=dict)
    loaded_particle_plists: tuple[Path, ...] = ()
    observed_files: set[Path] = field(default_factory=set)
    search_dirs: set[Path] = field(default_factory=set)
    # Per-(bone,display) sprite-space overrides, independent of global UV flags.
    # Keys are "<bone name>::<display index>".  See SKIN_OVERRIDE_OPTIONS.
    skin_overrides: dict[str, str] = field(default_factory=dict)
    # movement identity -> integer frame number -> immutable, authored-order pose.
    # Cached poses share sprite textures; they do not duplicate image pixels.
    pose_cache: dict[int, dict[int, tuple['PlacedSprite', ...]]] = field(default_factory=dict)
    pose_cache_frames: int = 0
    pose_cache_sprites: int = 0
    pose_cache_seconds: float = 0.0
    atlas_scopes: dict[str, Optional[Path]] = field(default_factory=dict)
    atlas_sprites: dict[Path, dict[str, Image.Image]] = field(default_factory=dict)


# Affine (a, b, c, d, tx, ty): (x,y)->(ax+cy+tx, bx+dy+ty)
# Hair sorting modes affect only bone order. No atlas, transform, UV, or
# animation timing is altered. "swap" compares the hair/headgear relationship
# against source Z order; the user can restore the authored ordering at any time.
HAIR_LAYER_LABELS = {
    '元データの順序': 'original',
    '髪と頭飾りを入替': 'swap',
    '髪を手前に': 'front',
    '髪を奥に': 'back',
}
HAIR_LAYER_DEFAULT = '髪と頭飾りを入替'

AFFINE_ID = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)


def matrix_mul(m: tuple[float, ...], n: tuple[float, ...]) -> tuple[float, ...]:
    a,b,c,d,x,y = m
    e,f,g,h,u,v = n
    return (a*e+c*f, b*e+d*f, a*g+c*h, b*g+d*h,
            a*u+c*v+x, b*u+d*v+y)


def matrix_apply(m: tuple[float, ...], x: float, y: float) -> tuple[float, float]:
    return (m[0]*x+m[2]*y+m[4], m[1]*x+m[3]*y+m[5])


def node_matrix(node: Mapping[str, Any]) -> tuple[float, ...]:
    """Cocos Studio TransformHelp::nodeToMatrix (column-vector affine).

    X-axis = scaleX * (cos(skewY), sin(skewY));
    Y-axis = scaleY * (sin(skewX), cos(skewX)).
    Crucially, kX controls the *second column* and kY the first column.
    Interchanging these is invisible for a pure rotation (kY == -kX),
    but changes reflected/sheared skins, explaining the v21 left-side bug.
    """
    x = _numeric(node, 'x')
    y = _numeric(node, 'y')
    sx = _numeric(node, 'cX', 1.0)
    sy = _numeric(node, 'cY', 1.0)
    kx = _numeric(node, 'kX')
    ky = _numeric(node, 'kY')
    return (sx * math.cos(ky), sx * math.sin(ky),
            sy * math.sin(kx), sy * math.cos(kx), x, y)


def _normal_name(filename: str) -> str:
    return Path(filename.replace('\\', '/')).stem.casefold()


def _asset_file(base: Path, value: str) -> Optional[Path]:
    """Only local paths under ExportJson's directory are trusted."""
    if not isinstance(value, str) or not value.strip():
        return None
    cleaned = value.replace('\\', '/')
    candidate = Path(cleaned)
    if candidate.is_absolute() or '..' in candidate.parts:
        return None
    root = base.resolve()
    absolute = (root / candidate).resolve()
    if absolute != root and root in absolute.parents and absolute.is_file():
        return absolute
    return None


def _load_limited_image(path: Path) -> Image.Image:
    with Image.open(path) as img:
        if img.width * img.height > MAX_TEXTURE_PIXELS:
            raise ValueError(f"画像が大きすぎます: {path.name}")
        return img.convert('RGBA')


PARTICLE_EMBEDDED_MAX_BYTES = 16 * 1024 * 1024
PARTICLE_MAX_ACTIVE = 128  # Preview safety limit, independent of authored maxParticles
PARTICLE_TIMEBASE_FPS = 60.0


def classify_plist(root: Any) -> str:
    """A particle emitter plist is NOT a sprite-frame atlas, even if referenced in config_file_path."""
    if not isinstance(root, dict):
        return 'unknown'
    if isinstance(root.get('frames'), (dict, list)):
        return 'atlas'
    if all(key in root for key in ('emitterType', 'maxParticles', 'particleLifespan')):
        return 'particle'
    return 'unknown'


def decode_particle_embedded_image(compressed: bytes) -> Image.Image:
    """Decode embedded PNG/TIFF bytes, including gzip-wrapped images."""
    if not isinstance(encoded, (str, bytes)) or len(encoded) > PARTICLE_EMBEDDED_MAX_BYTES * 2:
        raise ValueError('パーティクル画像のデータサイズが不正です')
    try:
        compressed = base64.b64decode(encoded, validate=True) if isinstance(encoded, str) else encoded
        if compressed[:2] == b'\x1f\x8b':
            inflater = zlib.decompressobj(16 + zlib.MAX_WBITS)
            content = inflater.decompress(compressed, PARTICLE_EMBEDDED_MAX_BYTES + 1)
            if not inflater.eof or len(content) > PARTICLE_EMBEDDED_MAX_BYTES:
                raise ValueError('展開後のパーティクル画像が大きすぎます')
        else:
            content = compressed
        with Image.open(io.BytesIO(content)) as image:
            if image.width * image.height > MAX_TEXTURE_PIXELS:
                raise ValueError('パーティクル画像が大きすぎます')
            # Particle Designer and older Cocos Studio emitters may embed
            # TIFF pixel data while declaring a .png textureFileName.
            # Check the decoded image's actual container, not the filename.
            if image.format not in ('PNG', 'TIFF'):
                raise ValueError(f'未対応のパーティクル内蔵画像形式: {image.format}')
            return image.convert('RGBA')
    except (ValueError, OSError, TypeError, zlib.error,
            UnidentifiedImageError) as exc:
        raise ValueError(f'パーティクル内蔵画像を復元できません: {exc}') from exc


def load_particle_definition(plist_path: Path, sheet: Mapping[str, Any],
                             external_png: Optional[Path] = None, *,
                             observed_files: Optional[set[Path]] = None) -> ParticleDef:
    """Load particle parameters and an external or embedded texture image."""
    if classify_plist(sheet) != 'particle':
        raise ValueError('パーティクル設定ファイルではありません')
    if isinstance(sheet.get('textureImageData'), bytes) and sheet['textureImageData']:
        image = decode_particle_embedded_image(sheet['textureImageData'])
        return ParticleDef(plist_path, sheet, image, "embedded")
    texture_path = external_png
    if texture_path is None or not texture_path.is_file():
        reference = sheet.get('textureFileName')
        texture_path = _relative_texture_path(plist_path, reference) if isinstance(reference, str) else None
    if texture_path is None:
        raise FileNotFoundError('パーティクル画像がありません (textureFileName / textureImageData)')
    if observed_files is not None:
        observed_files.add(texture_path)
    return ParticleDef(plist_path, sheet, _load_limited_image(texture_path), texture_path=texture_path)


def _particle_number(settings: Mapping[str, Any], key: str, default: float = 0.0) -> float:
    value = settings.get(key, default)
    try:
        number = float(value)
        return number if math.isfinite(number) else default
    except (TypeError, ValueError):
        return default


def _particle_random(index: int, salt: int) -> float:
    """Stable pseudo-random value in [-1,1], regardless of hash randomization."""
    value = ((index + 1) * 747796405 + (salt + 1) * 2891336453) & 0xffffffff
    value = (value ^ (value >> 16)) * 2246822519 & 0xffffffff
    value ^= value >> 13
    return (value / 0xffffffff) * 2.0 - 1.0


def _particle_emission_start(frames: tuple[Mapping[str, Any], ...],
                             index: float, default_index: int) -> Optional[float]:
    """Return the start of the current visible interval, or None if invisible."""
    initial = int(frames[0].get('dI', default_index)) if frames else default_index
    visible = initial >= 0
    start = 0.0 if visible else None
    previous = visible
    for frame in frames:
        fi = _numeric(frame, 'fi')
        if fi > index:
            break
        visible = int(frame.get('dI', default_index)) >= 0
        if visible and not previous:
            start = fi
        elif not visible:
            start = None
        previous = visible
    return start if visible else None


def particle_placements(bone: BoneDef, effect: ParticleDef,
                        transform: tuple[float, ...], world_frame: float,
                        visible_start: float, z: float) -> list['PlacedSprite']:
    """Deterministic GRAVITY-mode particle preview, keyed by animation frame.

    Uses source life/rate/velocity/size/rotation and the plist blend factors.
    This is a simplified deterministic preview, not an exact particle engine.
    """
    settings = effect.settings
    if int(_particle_number(settings, 'emitterType')) != 0:
        return []  # Radius mode is deliberately not approximated as gravity.
    max_count = min(PARTICLE_MAX_ACTIVE, max(0, int(_particle_number(settings, 'maxParticles'))))
    life_base = _particle_number(settings, 'particleLifespan', 1.0)
    life_var = abs(_particle_number(settings, 'particleLifespanVariance'))
    if not max_count or life_base <= 0:
        return []
    rate = max_count / life_base
    elapsed = max(0.0, (world_frame - visible_start) / PARTICLE_TIMEBASE_FPS)
    duration = _particle_number(settings, 'duration', -1)
    last_birth = elapsed if duration < 0 else min(duration, elapsed)
    if last_birth <= 0:
        return []
    first_idx = max(0, math.floor((elapsed - life_base - life_var) * rate) - 1)
    last_idx = min(math.ceil(last_birth * rate), first_idx + PARTICLE_MAX_ACTIVE * 4)
    particle_image = effect.image
    texture = TextureDef(effect.plist_path.stem, particle_image.width,
                         particle_image.height, .5, .5)
    result = []
    particle_blend = _blend_for_state({
        'bd_src': int(_particle_number(settings, 'blendFuncSource', 770)),
        'bd_dst': int(_particle_number(settings, 'blendFuncDestination', 771)),
    })
    for idx in range(first_idx, last_idx):
        birth = (idx + 0.5) / rate
        age = elapsed - birth
        life = max(0.01, life_base + life_var * _particle_random(idx, 17))
        if age < 0 or age >= life:
            continue
        angle = math.radians(_particle_number(settings, 'angle') +
                             _particle_random(idx, 1) * _particle_number(settings, 'angleVariance'))
        speed = (_particle_number(settings, 'speed') +
                 _particle_random(idx, 2) * _particle_number(settings, 'speedVariance'))
        ox = _particle_random(idx, 3) * _particle_number(settings, 'sourcePositionVariancex')
        oy = _particle_random(idx, 4) * _particle_number(settings, 'sourcePositionVariancey')
        px = ox + math.cos(angle) * speed * age + .5 * _particle_number(settings, 'gravityx') * age * age
        py = oy + math.sin(angle) * speed * age + .5 * _particle_number(settings, 'gravityy') * age * age
        start_size = max(0.1, _particle_number(settings, 'startParticleSize', particle_image.width) +
                         _particle_random(idx, 5) * _particle_number(settings, 'startParticleSizeVariance'))
        finish_size = _particle_number(settings, 'finishParticleSize', -1)
        if finish_size < 0:
            finish_size = start_size
        else:
            finish_size = max(0.1, finish_size + _particle_random(idx, 6) *
                              _particle_number(settings, 'finishParticleSizeVariance'))
        size = start_size + (finish_size - start_size) * min(1.0, age / life)
        scale = size / max(particle_image.width, particle_image.height)
        rotation_start = (_particle_number(settings, 'rotationStart') +
                          _particle_random(idx, 7) * _particle_number(settings, 'rotationStartVariance'))
        rotation_finish = (_particle_number(settings, 'rotationEnd') +
                           _particle_random(idx, 8) * _particle_number(settings, 'rotationEndVariance'))
        rotation = math.radians(rotation_start + (rotation_finish - rotation_start) * min(1.0, age / life))
        co, si = math.cos(rotation) * scale, math.sin(rotation) * scale
        local = (co, si, -si, co, px, py)
        # Particle Designer color curve (linear; deterministic preview).
        progress = min(1.0, age / life)
        channels = []
        for component in ('Red', 'Green', 'Blue', 'Alpha'):
            name = component.lower()
            start_color = _particle_number(settings, 'startColor' + component, 1.0)
            end_color = _particle_number(settings, 'finishColor' + component, 1.0)
            start_color += _particle_random(idx, 19 + len(channels)) * _particle_number(
                settings, 'startColorVariance' + component)
            end_color += _particle_random(idx, 23 + len(channels)) * _particle_number(
                settings, 'finishColorVariance' + component)
            channels.append(max(0, min(255, round(255 * (
                start_color + (end_color - start_color) * progress)))))
        result.append(PlacedSprite(bone.name, 'particle:' + effect.plist_path.name,
                                   texture, particle_image, matrix_mul(transform, local), z,
                                   particle_blend, tuple(channels)))
    return result


def _list_names(value: Any) -> tuple[str, ...]:
    if isinstance(value, list):
        return tuple(s for s in value if isinstance(s, str))
    if isinstance(value, str):
        return (value,)
    return ()


def _export_array(value: Any, field: str) -> list[Any]:
    """Cocos Studio may serialize an omitted collection as JSON null.

    Treat null as an empty collection, but reject other malformed values with
    an actionable error instead of raising an internal iteration TypeError.
    """
    if value is None:
        return []
    if not isinstance(value, list):
        raise ValueError(f'{field}: 配列または null が必要です')
    return value


def _armature_sprite_names(model: ArmatureModel) -> tuple[str, ...]:
    """Names eligible for lookup outside an explicitly selected atlas."""
    names = {}
    displayed = set()
    for bone in model.bones:
        for display in bone.displays:
            if display.kind == 0 and display.name:
                name = _normal_name(display.name)
                if name:
                    displayed.add(name)
                    if _display_atlas(display, model.textures.get(name)) is None:
                        names.setdefault(name, None)
    for name, texture in model.textures.items():
        if name not in displayed and texture.plist is None:
            names.setdefault(name, None)
    return tuple(names)


def _display_atlas(display: DisplayDef, texture: Optional[TextureDef]) -> Optional[str]:
    if display.plist is not None:
        return display.plist
    return texture.plist if texture is not None else None


def _armature_image(model: ArmatureModel, name: str, scope: Optional[str]) -> Optional[Image.Image]:
    if scope is None:
        return model.sprites.get(name)
    path = model.atlas_scopes.get(scope)
    return model.atlas_sprites.get(path, {}).get(name) if path is not None else None


def _loose_armature_paths(model: ArmatureModel, base: Path, allowed_root: Optional[Path],
                         packed_names: set[str]) -> dict[str, Path]:
    names = [name for name in _armature_sprite_names(model) if name not in packed_names]
    extensions = ('.png', '.webp', '.jpg')
    references = [name + ext for name in names for ext in extensions]
    ambiguous = set()
    resolved = dict(zip(references, resolve_dependencies(
        base, references, allowed_root, ambiguous=ambiguous, search_dirs=model.search_dirs)))
    paths = {}
    for name in names:
        for extension in extensions:
            reference = name + extension
            if reference in ambiguous:
                model.warnings.append(f'参照ファイル: ExportJson の参照先が一意ではありません。 {reference}')
                break
            path = resolved[reference]
            if path is not None:
                paths[name] = path
                break
    return paths


def _plist_reference(value: Any) -> Optional[str]:
    if value is None:
        return None
    if not isinstance(value, str):
        raise ValueError('アトラス参照には plist のパスを指定してください。')
    return value


def parse_exportjson(path: Path, armature_name: Optional[str] = None) -> ArmatureModel:
    path = path.expanduser().resolve()
    root = read_exportjson_document(path)
    if classify_document(root) != 'armature':
        raise ValueError('armature_data 配列を持つ ExportJson が必要です')
    return _parse_armature(path, root, armature_name)


def _parse_armature(path: Path, root: dict[str, Any], armature_name: Optional[str] = None) -> ArmatureModel:
    armlist = root['armature_data']
    if not armlist or not isinstance(armlist[0], dict):
        raise ValueError('armature_data にアーマチュアがありません')
    arm = (next((a for a in armlist if isinstance(a, dict) and a.get('name') == armature_name), None)
           if armature_name is not None else armlist[0])
    if arm is None:
        raise ValueError(f'選択したArmatureがExportJson内にありません: {armature_name}')
    raw_bones = _export_array(arm.get('bone_data'), 'bone_data')
    if len(raw_bones) > ARMATURE_BONE_LIMIT:
        raise ValueError('bone_data の形式または件数が不正です')
    warnings = []
    bones = []
    names = set()
    for raw in raw_bones:
        if not isinstance(raw, dict) or not isinstance(raw.get('name'), str):
            warnings.append('不正な bone_data を省略しました')
            continue
        name = raw['name']
        if name in names:
            warnings.append(f'重複ボーンを省略: {name}')
            continue
        names.add(name)
        displays = []
        for item in _export_array(raw.get('display_data'), f'{name}.display_data'):
            if not isinstance(item, dict):
                continue
            skins = item.get('skin_data', [])
            skin = skins[0] if isinstance(skins, list) and skins and isinstance(skins[0], dict) else {}
            kind = int(item.get('displayType', 0))
            # Particle displays refer to their emitter plist, not a sprite name.
            reference = item.get('plist', '') if kind == 2 else item.get('name', '')
            scope = _plist_reference(item.get('plist')) if kind == 0 else None
            displays.append(DisplayDef(str(reference), kind, skin, scope))
        bones.append(BoneDef(name, str(raw.get('parent', '')), raw,
                             _numeric(raw, 'z'), int(raw.get('dI', 0)), tuple(displays)))
    if not bones:
        raise ValueError('有効なボーンがありません')
    textures = {}
    if root.get('texture_data') is None:
        warnings.append('texture_data が null のため、画像寸法は参照 plist/PNG から取得します')
    for item in _export_array(root.get('texture_data'), 'texture_data'):
        if not isinstance(item, dict) or not isinstance(item.get('name'), str):
            continue
        name = _normal_name(item['name'])
        w = round(_numeric(item, 'width'))
        h = round(_numeric(item, 'height'))
        if w <= 0 or h <= 0 or w*h > MAX_TEXTURE_PIXELS:
            warnings.append(f'画像寸法を省略: {name}')
            continue
        textures[name] = TextureDef(name, w, h, _numeric(item, 'pX', 0.5),
                                    _numeric(item, 'pY', 0.5), _plist_reference(item.get('plistFile')))
    movements = []
    raw_anims = _export_array(root.get('animation_data'), 'animation_data')
    for anim in raw_anims:
        if not isinstance(anim, dict) or anim.get('name') != arm.get('name'):
            continue
        for mov in _export_array(anim.get('mov_data'), 'mov_data'):
            if not isinstance(mov, dict):
                continue
            duration = int(mov.get('dr', 1))
            timelines = {}
            for timeline in _export_array(mov.get('mov_bone_data'), 'mov_bone_data'):
                if not isinstance(timeline, dict) or not isinstance(timeline.get('name'), str):
                    continue
                frames = [f for f in _export_array(timeline.get('frame_data'), 'frame_data')
                          if isinstance(f, dict)]
                frames.sort(key=lambda f: _numeric(f, 'fi'))
                timelines[timeline['name']] = tuple(frames)
            if duration <= 0:
                # Some exports contain zero/negative-duration movements. They
                # remain valid named actions (notably static/transition poses).
                # Do not silently discard them: use the last authored keyframe
                # when one exists, otherwise make a one-frame static action.
                latest = max((_numeric(frame, 'fi')
                              for frames in timelines.values() for frame in frames),
                             default=0.0)
                duration = max(1, int(math.floor(latest)) + 1)
            if duration > MOVEMENT_FRAME_LIMIT:
                warnings.append(f'動作の時間長が上限を超えています: {mov.get("name", "?")}')
                continue
            movements.append(MovementDef(str(mov.get('name', 'unnamed')), duration,
                                         bool(mov.get('lp', False)), timelines))
    if not movements:
        movements.append(MovementDef('静止姿勢', 1, False, {}))
    return ArmatureModel(path, str(arm.get('name', path.stem)), tuple(bones), textures,
                         tuple(movements), {}, warnings,
                         _list_names(root.get('config_file_path')),
                         _list_names(root.get('config_png_path')))


def resolve_armature_images(model: ArmatureModel,
                            explicit_plist: Optional[Path] = None,
                            explicit_image: Optional[Path] = None,
                            rotation: str = 'cw',
                            allowed_root: Optional[Path] = None) -> None:
    """Automatically load ExportJson companion atlas + texture and sprite regions.

    An explicit path takes priority. The ExportJson's config_file_path and
    config_png_path entries are next; matching basename is required for
    multi-page atlases to prevent pairing an unrelated image with a plist.
    Missing assets leave visible placeholders and a diagnostic warning.
    """
    model.sprites.clear()
    model.atlas_scopes.clear()
    model.atlas_sprites.clear()
    model.pose_cache.clear()
    model.pose_cache_frames = 0
    model.pose_cache_sprites = 0
    model.pose_cache_seconds = 0.0
    model.loaded_plists = ()
    model.loaded_images = ()
    model.particle_effects.clear()
    model.loaded_particle_plists = ()
    model.observed_files.clear()
    model.search_dirs.clear()
    model.warnings[:] = [w for w in model.warnings if not w.startswith(
        ('画像がありません:', 'アトラス:', 'パーティクル:', '未解決画像:', '参照ファイル:',
         '寸法差:', 'アトラス未収録:'))]
    base = model.json_path.parent

    def resolve(references):
        return resolve_dependencies(base, references, allowed_root, model.warnings,
                                    search_dirs=model.search_dirs)

    def validated_override(path: Path) -> Path:
        resolved = path.expanduser().resolve()
        if allowed_root is not None and not resolved.is_relative_to(allowed_root.resolve()):
            raise ValueError(f'許可された素材Rootの外にある参照素材です: {resolved.name}')
        if not resolved.is_file():
            raise FileNotFoundError(f'指定されたファイルが存在しません: {resolved}')
        return resolved

    if explicit_plist is not None:
        plist_paths = [validated_override(explicit_plist)]
        requested = {Path(p).name.casefold() for p in model.config_plists}
        if requested and plist_paths[0].name.casefold() not in requested:
            model.warnings.append('参照 plist が ExportJson の指定と異なります: '
                                  + plist_paths[0].name + ' / ' + ', '.join(sorted(requested)))
    else:
        resolved_plists = list(zip(model.config_plists, resolve(list(model.config_plists))))
        plist_paths = [path for _, path in resolved_plists if path is not None]
        missing_plists = [name for name, path in resolved_plists if path is None]
        if missing_plists:
            model.warnings.append('参照ファイル: plist が見つかりません: ' + ', '.join(missing_plists))
    requested_scopes = dict.fromkeys(
        scope for bone in model.bones for display in bone.displays
        if display.kind == 0 and display.name
        if (scope := _display_atlas(display, model.textures.get(_normal_name(display.name)))) is not None
    )
    model.atlas_scopes.update(zip(requested_scopes, resolve(list(requested_scopes))))
    if explicit_image is not None:
        image_paths = [validated_override(explicit_image)]
    else:
        resolved_images = list(zip(model.config_images, resolve(list(model.config_images))))
        image_paths = [path for _, path in resolved_images if path is not None]
        missing_images = [name for name, path in resolved_images if path is None]
        if missing_images:
            model.warnings.append('参照ファイル: 画像が見つかりません: ' + ', '.join(missing_images))
    # Metadata may have omitted one or both companion entries. Only try the
    # ExportJson's exact basename, never the first arbitrary image in a folder.
    prefix = model.json_path.stem
    if not plist_paths and not model.config_plists:
        match, = resolve([f'{prefix}0.plist'])
        if match is not None:
            plist_paths.append(match)
    if not image_paths and not model.config_images:
        match, = resolve([f'{prefix}0.png'])
        if match is not None:
            image_paths.append(match)
    if explicit_plist is None:
        plist_paths.extend(path for path in model.atlas_scopes.values() if path is not None)

    model.observed_files.update(plist_paths)
    model.observed_files.update(image_paths)
    model.search_dirs.add(base)
    model.search_dirs.update(path.parent for path in plist_paths)

    # Classify each referenced plist before trying to interpret it as a sprite
    # atlas. Cocos Studio includes Particle Designer emitters in the same
    # config_file_path array as sprite atlases.
    sheets: dict[Path, tuple[object, bytes | None]] = {}
    atlas_paths: list[Path] = []
    particle_paths: list[Path] = []
    packed_sprite_names: set[str] = set()
    inspected_plists = 0
    for candidate in dict.fromkeys(plist_paths):
        try:
            with candidate.open('rb') as stream:
                decoded = load_atlas_document(stream)
                sheet, _ = decoded
            kind = classify_plist(sheet)
            if kind == 'atlas':
                sheets[candidate] = decoded
                atlas_paths.append(candidate)
                records, _, _ = _frame_entries(sheet['frames'])
                packed_sprite_names.update(_normal_name(name) for name, _ in records)
                inspected_plists += 1
            elif kind == 'particle':
                sheets[candidate] = decoded
                particle_paths.append(candidate)
            else:
                model.warnings.append(f'参照ファイル: {candidate.name}: 未対応の plist 構造です')
        except (OSError, ValueError, TypeError, plistlib.InvalidFileException) as exc:
            model.warnings.append(f'参照ファイル: {candidate.name}: {exc}')
    loaded_plists: list[Path] = []
    loaded_images: list[Path] = []
    loaded_particles: list[Path] = []
    for plist_path in particle_paths:
        sheet, _ = sheets[plist_path]
        match = next((p for p in image_paths if p.stem.casefold() == plist_path.stem.casefold()), None)
        try:
            effect = load_particle_definition(plist_path, sheet, match, observed_files=model.observed_files)
            model.particle_effects[plist_path.name.casefold()] = effect
            loaded_particles.append(plist_path)
            if effect.texture_path is not None and effect.texture_path not in loaded_images:
                loaded_images.append(effect.texture_path)
        except (OSError, ValueError, TypeError, UnidentifiedImageError) as exc:
            model.warnings.append(f'パーティクル: {plist_path.name}: {exc}')
    model.loaded_particle_plists = tuple(loaded_particles)
    sprite_pages = []
    sprite_atlases = []
    scoped_paths = set(model.atlas_scopes.values())
    for plist_path in atlas_paths:
        # The corresponding page image uses the same stem as the plist.
        match = next((p for p in image_paths if p.stem.casefold() == plist_path.stem.casefold()), None)
        if match is None and explicit_image is not None:
            match = image_paths[0]
        if match is None and len(plist_paths) == 1 and len(image_paths) == 1:
            match = image_paths[0]
        try:
            atlas = load_atlas(plist_path, match, decoded=sheets[plist_path], observed_files=model.observed_files)
        except (OSError, ValueError, TypeError, plistlib.InvalidFileException,
                UnidentifiedImageError) as exc:
            model.warnings.append(f'アトラス: {plist_path.name}: {exc}')
            continue
        loaded_plists.append(atlas.plist_path)
        if atlas.texture_path not in loaded_images:
            loaded_images.append(atlas.texture_path)
        model.warnings.extend(f'アトラス: {w}' for w in atlas.warnings[:20])
        names = [_normal_name(frame.name) for frame in atlas.frames]
        sprite_pages.append(names)
        sprite_atlases.append(atlas.plist_path)
        keep_scoped = atlas.plist_path in scoped_paths
        page = model.atlas_sprites.setdefault(atlas.plist_path, {}) if keep_scoped else {}
        for key, frame in zip(names, atlas.frames):
            if key not in page and (keep_scoped or key not in model.sprites):
                try:
                    image = extract_sprite(atlas.image, frame, rotation)
                    page[key] = image
                    model.sprites.setdefault(key, image)
                except ValueError as exc:
                    model.warnings.append(f'アトラス: {exc}')

    ambiguous, scoped_duplicates = sprite_ambiguities(sprite_pages)
    for atlas, duplicates in zip(sprite_atlases, scoped_duplicates):
        page = model.atlas_sprites.get(atlas)
        if page is None:
            continue
        for name in duplicates:
            page.pop(name, None)
    for name in sorted(ambiguous):
        model.sprites.pop(name, None)
        model.warnings.append(f'アトラス: スプライト名が一意ではありません: {name}')

    for bone in model.bones:
        for display in bone.displays:
            if display.kind != 0 or not display.name:
                continue
            name = _normal_name(display.name)
            scope = _display_atlas(display, model.textures.get(name))
            if scope is not None and _armature_image(model, name, scope) is None:
                message = f'未解決画像: {name} ({scope})'
                if message not in model.warnings:
                    model.warnings.append(message)

    loose_paths = _loose_armature_paths(model, base, allowed_root, set(model.sprites) | ambiguous)
    if inspected_plists:
        orphan_names = [name for name in _armature_sprite_names(model)
                        if name in model.textures and name not in packed_sprite_names
                        and name not in loose_paths]
        if orphan_names:
            model.warnings.append('アトラス未収録: ' + ', '.join(orphan_names[:35]) +
                                  (f' (ほか {len(orphan_names)-35} 件)' if len(orphan_names)>35 else '') +
                                  '。該当する元画像を別途用意する必要があります。')
    model.observed_files.update(loose_paths.values())
    for tex_name, match in loose_paths.items():
        try:
            model.sprites[tex_name] = _load_limited_image(match)
            if match not in loaded_images:
                loaded_images.append(match)
        except (OSError, ValueError) as exc:
            model.warnings.append(f'画像がありません: {match.name} ({exc})')
    model.loaded_plists = tuple(loaded_plists)
    model.loaded_images = tuple(loaded_images)
    discrepancies = []
    for name, texture in model.textures.items():
        source = model.sprites.get(name)
        if source is None:
            continue
        ratio_x = texture.width / source.width
        ratio_y = texture.height / source.height
        if not (0.8 <= ratio_x <= 1.2 and 0.8 <= ratio_y <= 1.2):
            discrepancies.append((name, source.size, (texture.width, texture.height)))
    if discrepancies:
        examples = ', '.join(
            f'{name}: atlas={actual[0]}x{actual[1]}, JSON={configured[0]}x{configured[1]}'
            for name, actual, configured in discrepancies[:6]
        )
        model.warnings.append(
            f'寸法差: {len(discrepancies)} パーツはアトラス元寸法と JSON 寸法が異なります。'
            f' 描画はアトラス元寸法を優先します。 {examples}'
        )
    missing = [name for name in _armature_sprite_names(model) if name not in model.sprites]
    if missing:
        if not loaded_plists and atlas_paths:
            model.warnings.append('参照ファイル: スプライトアトラス用の PNG がありません: '
                                  + ', '.join(p.name for p in atlas_paths))
        elif not loaded_plists and not atlas_paths and model.config_plists:
            model.warnings.append('参照ファイル: スプライトアトラス plist を検出できませんでした')
        model.warnings.append(f'未解決画像: {len(missing)} 個の画像が見つからず描画されません: '
                              + ', '.join(missing[:35])
                              + (f' (ほか {len(missing)-35} 件)' if len(missing) > 35 else ''))


def easing_percent(ratio: float, easing: int) -> float:
    """CocoStudio legacy numeric tween codes (non-overshooting curves).

    The Cocos2d 1.x tween enumeration includes sine, quadratic, cubic and
    quartic variants. Other/custom codes deliberately fall back to linear;
    guessing a spring or Bezier curve can move the limb outside its endpoints.
    """
    t = max(0.0, min(1.0, ratio))
    if easing == 1:  # Sine_EaseIn
        return 1.0 - math.cos(t * math.pi / 2.0)
    if easing == 2:  # Sine_EaseOut (early Cocostudio enum)
        return math.sin(t * math.pi / 2.0)
    if easing == 3:  # Sine_EaseInOut
        return (1.0 - math.cos(math.pi * t)) / 2.0
    if easing in (4, 7, 10):  # Quad/Cubic/Quart EaseIn
        return t ** {4: 2, 7: 3, 10: 4}[easing]
    if easing in (5, 8, 11):  # Quad/Cubic/Quart EaseOut
        power = {5: 2, 8: 3, 11: 4}[easing]
        return 1.0 - (1.0 - t) ** power
    if easing in (6, 9, 12):  # EaseInOut
        power = {6: 2, 9: 3, 12: 4}[easing]
        return (2.0 ** (power - 1) * t ** power if t < 0.5
                else 1.0 - ((-2.0 * t + 2.0) ** power) / 2.0)
    return t


def frame_state(frames: tuple[Mapping[str, Any], ...], index: float) -> Optional[dict[str, Any]]:
    """Evaluate animation transforms without reinterpreting authored rotations.

    Frame `fi` values are absolute timeline positions. `dI`, `z` and visibility
    are discrete keyframe properties, whereas spatial transforms are tweened.
    Rotations must preserve their authored winding (e.g. +5 radians): wrapping
    to the nearest ±pi path reverses large arm/leg motions.
    """
    if not frames:
        return None
    positions = [_numeric(f, 'fi') for f in frames]
    i = max(0, bisect.bisect_right(positions, index) - 1)
    src = frames[i]
    result = dict(src)
    if i + 1 >= len(frames) or not bool(src.get('tweenFrame', True)):
        return result
    nextframe = frames[i + 1]
    f0, f1 = positions[i], positions[i + 1]
    if f1 <= f0 or index >= f1:
        return result
    ratio = easing_percent((index - f0) / (f1 - f0), int(src.get('twE', 0)))
    for key, default in (('x', 0.0), ('y', 0.0), ('cX', 1.0),
                         ('cY', 1.0), ('kX', 0.0), ('kY', 0.0)):
        start = _numeric(src, key, default)
        end = _numeric(nextframe, key, default)
        result[key] = start + (end - start) * ratio
    # Color tween (if authored): same easing as the transform, absent = white.
    if isinstance(src.get('color'), Mapping) or isinstance(nextframe.get('color'), Mapping):
        c0 = _color_for_state(src)
        c1 = _color_for_state(nextframe)
        result['color'] = dict(zip(('r', 'g', 'b', 'a'),
                                   (int(round(a + (b - a) * ratio))
                                    for a, b in zip(c0, c1))))
    return result


def armature_raster_tracks(model: ArmatureModel, bones: list[BoneDef], movement: MovementDef,
                          frames: list[int]) -> list[dict]:
    def components(node: Mapping[str, Any]) -> list[float]:
        return [_numeric(node, field, default) for field, default in
                (('x', 0), ('y', 0), ('cX', 1), ('cY', 1), ('kX', 0), ('kY', 0))]

    def display(bone: BoneDef, state: Mapping[str, Any]) -> int:
        index = int(state.get('dI', bone.display_index))
        return index if 0 <= index < len(bone.displays) else -1

    def draw_fields(bone: BoneDef, state: Mapping[str, Any]) -> dict:
        try:
            blend = _blend_for_state(state)
        except (ValueError, TypeError, OverflowError):
            # Defer the original error until a sprite actually uses these factors.
            blend = None
        return {
            'blend': blend,
            'transform': components(state),
            'color': _color_for_state(state),
            'display': display(bone, state),
            'z': _numeric(state, 'z'),
        }

    def skin(bone: BoneDef, index: int) -> list[float] | None:
        display = bone.displays[index]
        if display.kind != 0:
            return None
        try:
            values = components(display.skin)
            sx, sy = skin_override_scale(model, bone, index)
        except ValueError:
            # Keep invalid skin diagnostics at the point where a sprite uses the skin.
            return None
        # Postmultiplying by a local flip scales the respective basis columns.
        values[2] *= sx
        values[3] *= sy
        return values

    tracks = []
    for bone in bones:
        timeline = movement.timelines.get(bone.name, ())
        track = {
            'rest': components(bone.rest),
            'display': display(bone, {}),
            'skins': [skin(bone, index) for index in range(len(bone.displays))],
        }
        if timeline and _numeric(timeline[0], 'fi') < 0:
            # The pinned shared timeline accepts only nonnegative key times.
            track['legacy_samples'] = [
                draw_fields(bone, frame_state(timeline, frame) or {}) for frame in frames
            ]
        else:
            track['keys'] = [{
                **draw_fields(bone, key),
                'frame': _numeric(key, 'fi'),
                'tween': int(key.get('twE', 0)) if key.get('tweenFrame', True) else None,
            } for key in timeline]
        tracks.append(track)
    return tracks


def combined_bone_components(rest: Mapping[str, Any],
                             animation: Optional[Mapping[str, Any]]) -> dict[str, float]:
    """CocoStudio VERSION_COMBINED: combine frame with bone setup components.

    Bone::update invokes TransformHelp::nodeConcat then subtracts one from the
    scale components. The original engine used a mutable TweenData; composing
    into a fresh dict avoids an older engine bug that accumulated rest data.
    """
    frame = animation or {}
    return {
        'x': _numeric(rest, 'x') + _numeric(frame, 'x'),
        'y': _numeric(rest, 'y') + _numeric(frame, 'y'),
        'cX': _numeric(rest, 'cX', 1.0) + _numeric(frame, 'cX', 1.0) - 1.0,
        'cY': _numeric(rest, 'cY', 1.0) + _numeric(frame, 'cY', 1.0) - 1.0,
        'kX': _numeric(rest, 'kX') + _numeric(frame, 'kX'),
        'kY': _numeric(rest, 'kY') + _numeric(frame, 'kY'),
    }


def combined_bone_matrix(rest: Mapping[str, Any],
                         animation: Optional[Mapping[str, Any]]) -> tuple[float, ...]:
    """Local matrix for a bone before parent-space inheritance."""
    return node_matrix(combined_bone_components(rest, animation))


@dataclass(frozen=True)
class CocosBoneWorld:
    """World *components*, not a parent-matrix product.

    CocoStudio Bone::applyParentTransform transforms the child position with
    the parent's world matrix, but inherits signed scale by multiplication
    and skew angles by addition. The resulting world matrix is rebuilt from
    these components. Matrix multiplication gives a different result for
    nonuniform scale + skew and for mirrored parents.
    """
    x: float
    y: float
    sx: float
    sy: float
    kx: float
    ky: float

    @property
    def matrix(self) -> tuple[float, ...]:
        return node_matrix({'x': self.x, 'y': self.y,
                            'cX': self.sx, 'cY': self.sy,
                            'kX': self.kx, 'kY': self.ky})


def cocos_parent_inherit(local: Mapping[str, Any],
                         parent: Optional[CocosBoneWorld]) -> CocosBoneWorld:
    x, y = _numeric(local, 'x'), _numeric(local, 'y')
    sx, sy = _numeric(local, 'cX', 1.0), _numeric(local, 'cY', 1.0)
    kx, ky = _numeric(local, 'kX'), _numeric(local, 'kY')
    if parent is None:
        return CocosBoneWorld(x, y, sx, sy, kx, ky)
    x, y = matrix_apply(parent.matrix, x, y)
    return CocosBoneWorld(x, y, sx * parent.sx, sy * parent.sy,
                          kx + parent.kx, ky + parent.ky)


# OpenGL enum values written by Cocos Studio as frame_data.bd_src / bd_dst.
# 776 (SRC_ALPHA_SATURATE) is supported in the CPU path; ModernGL does not
# expose it as a supported context.blend_func constant, so GPU falls back.
BLEND_FACTOR_NAMES = {
    0: 'ZERO', 1: 'ONE',
    768: 'SRC_COLOR', 769: 'ONE_MINUS_SRC_COLOR',
    770: 'SRC_ALPHA', 771: 'ONE_MINUS_SRC_ALPHA',
    772: 'DST_ALPHA', 773: 'ONE_MINUS_DST_ALPHA',
    774: 'DST_COLOR', 775: 'ONE_MINUS_DST_COLOR',
    776: 'SRC_ALPHA_SATURATE',
}
BLEND_DEFAULT = (770, 771)
COLOR_WHITE = (255, 255, 255, 255)


def _blend_for_state(state: Optional[Mapping[str, Any]]) -> tuple[int, int]:
    if state is None:
        return BLEND_DEFAULT
    source = int(state.get('bd_src', BLEND_DEFAULT[0]))
    dest = int(state.get('bd_dst', BLEND_DEFAULT[1]))
    if source not in BLEND_FACTOR_NAMES or dest not in BLEND_FACTOR_NAMES or dest == 776:
        raise ValueError(f'未対応のブレンド係数: src={source}, dst={dest}')
    return source, dest


def _color_for_state(state: Optional[Mapping[str, Any]]) -> tuple[int, int, int, int]:
    if not state or not isinstance(state.get('color'), Mapping):
        return COLOR_WHITE
    c = state['color']
    return tuple(max(0, min(255, int(round(float(c.get(key, 255))))))
                 for key in ('r', 'g', 'b', 'a'))


def _color_multiply(a: tuple[int, int, int, int],
                    b: tuple[int, int, int, int]) -> tuple[int, int, int, int]:
    return tuple((x * y + 127) // 255 for x, y in zip(a, b))


@dataclass(frozen=True)
class PlacedSprite:
    bone_name: str
    image_name: str
    texture: TextureDef
    image: Optional[Image.Image]
    matrix: tuple[float, ...]
    z: float
    blend: tuple[int, int] = BLEND_DEFAULT
    tint: tuple[int, int, int, int] = COLOR_WHITE


def adjust_hair_layer(placed: list[PlacedSprite], bones: tuple[BoneDef, ...],
                      mode: str = 'original') -> list[PlacedSprite]:
    """Override only the relative draw order of hair and its own head group.

    Cocos Studio authors use different head / hair / accessory Z values between
    the left/right rigs. A blanket Z inversion would corrupt all other parts.
    This operation leaves sprite transforms, images, bone visibility, and the
    relative order of all non-hair/ornament parts untouched.

    "swap" switches hair vs matching *headgear*, "front" places hair above
    its head and ornament, "back" places hair below them. Frames in which the
    relevant part is hidden simply retain their original ordering.
    """
    if mode not in ('original', 'swap', 'front', 'back'):
        raise ValueError(f'不明な髪レイヤー設定: {mode}')
    if mode == 'original' or len(placed) < 2:
        return placed

    result = list(placed)
    for hair in bones:
        if not any('hair' in display.name.casefold() for display in hair.displays):
            continue
        if not any(part.bone_name == hair.name for part in result):
            continue
        # Only consider siblings under the very same parent head.
        ornaments = [b.name for b in bones if b.parent == hair.parent and
                     ('headgia' in b.name.casefold().replace('_', '') or
                      any('headgia' in disp.name.casefold().replace('_', '')
                          for disp in b.displays))]
        # Do not move parts of a different head / facing rig.
        ornament_items = [part for part in result if part.bone_name in ornaments]
        head_item = next((part for part in result if part.bone_name == hair.parent), None)
        hair_item = next(part for part in result if part.bone_name == hair.name)
        if mode == 'swap':
            if not ornament_items:
                continue
            other = ornament_items[0]
            hair_idx = result.index(hair_item)
            ornament_idx = result.index(other)
            if hair_idx < ornament_idx:
                # Put the ornament immediately behind hair; keep hair's
                # absolute placement against unrelated body / limb sprites.
                result.remove(other)
                result.insert(result.index(hair_item), other)
            else:
                result.remove(hair_item)
                result.insert(result.index(other), hair_item)
        else:
            relatives = ornament_items + ([head_item] if head_item is not None else [])
            if not relatives:
                continue
            hair_idx = result.index(hair_item)
            relative_indices = [result.index(item) for item in relatives]
            if mode == 'front' and hair_idx < max(relative_indices):
                target = max(relatives, key=result.index)
                result.remove(hair_item)
                result.insert(result.index(target) + 1, hair_item)
            elif mode == 'back' and hair_idx > min(relative_indices):
                target = min(relatives, key=result.index)
                result.remove(hair_item)
                result.insert(result.index(target), hair_item)
    return result


# The rendering core does not guess UV orientation from determinant, filename,
# motion, or facing. Optional manual modes below are explicit user overrides.
REFLECTION_EPSILON = 1e-7
SKIN_OVERRIDE_OPTIONS = {
    '標準（Cocos Studio）': 'auto',
    '元データのまま': 'original',
    'X反転': 'x',
    'Y反転': 'y',
    'XY反転': 'xy',
    'X反転（旧設定互換）': 'auto_x',
    'Y反転（旧設定互換）': 'auto_y',
    'XY反転（旧設定互換）': 'auto_xy',
}
SKIN_OVERRIDE_FLIPS = {
    'auto': (1, 1), 'original': (1, 1),
    'x': (-1, 1), 'y': (1, -1), 'xy': (-1, -1),
    'auto_x': (-1, 1), 'auto_y': (1, -1), 'auto_xy': (-1, -1),
}


def skin_override_key(bone_name: str, display_index: int) -> str:
    return f'{bone_name}::{display_index}'


def skin_matrix_for_display(model: ArmatureModel, bone: BoneDef,
                            index: int) -> tuple[float, ...]:
    """Authored skin matrix, with explicit user override only (no heuristics)."""
    local = node_matrix(bone.displays[index].skin)
    sx, sy = skin_override_scale(model, bone, index)
    if (sx, sy) != (1, 1):
        local = matrix_mul(local, (float(sx), 0.0, 0.0, float(sy), 0.0, 0.0))
    return local


def skin_override_scale(model: ArmatureModel, bone: BoneDef, index: int) -> tuple[int, int]:
    mode = model.skin_overrides.get(skin_override_key(bone.name, index), 'auto')
    if mode not in SKIN_OVERRIDE_FLIPS:
        raise ValueError(f'不明なパーツ補正: {bone.name} dI={index}: {mode}')
    return SKIN_OVERRIDE_FLIPS[mode]


def validate_skin_overrides(model: ArmatureModel, values: Mapping[str, str]) -> dict[str, str]:
    """Reject invalid keys/modes rather than silently ignoring user settings."""
    valid = {skin_override_key(b.name, i) for b in model.bones
             for i in range(len(b.displays))}
    result = {}
    for key, mode in values.items():
        if not isinstance(key, str) or key not in valid:
            raise ValueError(f'存在しないボーン/画像の設定: {key!r}')
        if mode not in SKIN_OVERRIDE_FLIPS:
            raise ValueError(f'不正な補正モード: {key!r}: {mode!r}')
        if mode != 'auto':
            result[key] = mode
    return result


ArmatureRasterDraw = tuple[
    tuple[float, ...], tuple[int, int, int, int], Optional[int], float, Optional[tuple[int, int]],
    Optional[tuple[float, ...]],
]


def _compose_pose_uncached(model: ArmatureModel, movement: MovementDef, frame: float,
                           hidden: frozenset[str] = frozenset(),
                           hair_layer: str = 'original', *,
                           bone_draws: Mapping[str, ArmatureRasterDraw] | None = None) -> list[PlacedSprite]:
    """Compute the original pose. Used during precomputation and for subframes."""
    by_name = {bone.name: bone for bone in model.bones}
    world: dict[str, CocosBoneWorld] = {}
    active: set[str] = set()
    placed: list[PlacedSprite] = []

    def resolve(bone: BoneDef, depth: int = 0) -> CocosBoneWorld:
        if bone.name in world:
            return world[bone.name]
        if depth > ARMATURE_BONE_LIMIT or bone.name in active:
            raise ValueError(f'ボーン階層に循環参照があります: {bone.name}')
        active.add(bone.name)
        state = frame_state(movement.timelines.get(bone.name, ()), frame)
        local = combined_bone_components(bone.rest, state)
        parent_bone = by_name.get(bone.parent)
        parent = resolve(parent_bone, depth+1) if parent_bone is not None else None
        resolved = cocos_parent_inherit(local, parent)
        active.remove(bone.name)
        world[bone.name] = resolved
        return resolved

    for bone in model.bones:
        timeline = movement.timelines.get(bone.name, ())
        if bone_draws is None:
            transform = resolve(bone).matrix
            state = frame_state(timeline, frame)
            frame_color = _color_for_state(state)
            display_index = int(state.get('dI', bone.display_index)) if state else bone.display_index
            z = bone.z + _numeric(state, 'z') if state else bone.z
            blend = None
            sprite_matrix = None
        else:
            transform, frame_color, display_index, depth_offset, blend, sprite_matrix = bone_draws[bone.name]
            if display_index is None:
                continue
            z = bone.z + depth_offset
        if display_index < 0 or display_index >= len(bone.displays) or bone.name in hidden:
            continue
        display = bone.displays[display_index]
        if display.kind == 2:
            effect = model.particle_effects.get(Path(display.name).name.casefold())
            if effect is not None:
                start = _particle_emission_start(movement.timelines.get(bone.name, ()),
                                                 frame, bone.display_index)
                if start is not None:
                    particles = particle_placements(bone, effect, transform, frame, start, z)
                    for particle in particles:
                        placed.append(PlacedSprite(
                            particle.bone_name, particle.image_name, particle.texture,
                            particle.image, particle.matrix, particle.z, particle.blend,
                            _color_multiply(particle.tint, frame_color)))
            continue
        if display.kind != 0:
            continue
        name = _normal_name(display.name)
        texture = model.textures.get(name)
        image = _armature_image(model, name, _display_atlas(display, texture))
        if texture is None:
            if image is None:
                continue
            texture = TextureDef(name, image.width, image.height, .5, .5)
        if sprite_matrix is None:
            skin_matrix = skin_matrix_for_display(model, bone, display_index)
            sprite_matrix = matrix_mul(transform, skin_matrix)
        if blend is None:
            if bone_draws is not None:
                positions = [_numeric(key, 'fi') for key in timeline]
                index = bisect.bisect_right(positions, frame)
                state = timeline[max(0, index - 1)] if timeline else None
            blend = _blend_for_state(state)
        placed.append(PlacedSprite(bone.name, name, texture, image,
                                   sprite_matrix, z, blend, frame_color))
    placed.sort(key=lambda item: item.z)
    return adjust_hair_layer(placed, model.bones, hair_layer)


def precompute_pose_cache(model: ArmatureModel) -> tuple[int, int]:
    """Precompute EVERY integer animation frame once, including particles.

    Cache keys are (movement identity, frame number), so movements with identical
    display names cannot collide. The base pose is unhidden and source Z-ordered.
    Hair order and hidden bones are lightweight, reversible presentation filters.
    UV/screen direction, camera and zoom do not change any cached world matrix.
    All frames share existing Pillow images; no rendered bitmap is stored here.
    """
    beginning = time.perf_counter()
    # Clear any previous content first: overrides or newly loaded textures may
    # have changed world transforms / image references.
    model.pose_cache.clear()
    model.pose_cache_frames = 0
    model.pose_cache_sprites = 0
    model.pose_cache_seconds = 0.0
    cache: dict[int, dict[int, tuple[PlacedSprite, ...]]] = {}
    frame_count = 0
    sprite_count = 0
    try:
        for movement in model.movements:
            frame_map: dict[int, tuple[PlacedSprite, ...]] = {}
            for frame_index in range(movement.duration):
                pose = tuple(_compose_pose_uncached(model, movement, float(frame_index)))
                frame_map[frame_index] = pose
                frame_count += 1
                sprite_count += len(pose)
            cache[id(movement)] = frame_map
    except Exception:
        # Never retain a partially populated cache if loading was interrupted.
        cache.clear()
        raise
    model.pose_cache = cache
    model.pose_cache_frames = frame_count
    model.pose_cache_sprites = sprite_count
    model.pose_cache_seconds = time.perf_counter() - beginning
    return frame_count, sprite_count


def compose_pose(model: ArmatureModel, movement: MovementDef, frame: float,
                 hidden: frozenset[str] = frozenset(),
                 hair_layer: str = 'original') -> list[PlacedSprite]:
    """Retrieve an integer-frame pose in O(1), then apply display-only filters.

    A Tk slider can also produce fractional positions. Such subframes keep the
    original tween calculation, rather than silently rounding to a nearby pose.
    """
    frame_map = model.pose_cache.get(id(movement))
    # Use the same key as the animation frames (no quantization drift).
    base = None
    if frame_map is not None and isinstance(frame, (int, float)) and math.isfinite(frame):
        if frame == int(frame):
            base = frame_map.get(int(frame))
    if base is None:
        return _compose_pose_uncached(model, movement, frame, hidden, hair_layer)
    placed = ([part for part in base if part.bone_name not in hidden]
              if hidden else list(base))
    return adjust_hair_layer(placed, model.bones, hair_layer)


def sprite_size(item: PlacedSprite) -> tuple[int, int]:
    """Use the original size reconstructed from the atlas.

    JSON dimensions are used solely as a fallback for a missing image's
    diagnostic placeholder; they never resize an available atlas sprite.
    """
    return item.image.size if item.image is not None else (item.texture.width, item.texture.height)


def image_polygon(item: PlacedSprite) -> list[tuple[float,float]]:
    tex = item.texture
    width, height = sprite_size(item)
    left = -tex.pivot_x*width
    right = left + width
    bottom = -tex.pivot_y*height
    top = bottom + height
    return [matrix_apply(item.matrix, x,y) for x,y in
            ((left,top),(right,top),(right,bottom),(left,bottom))]


def alignment_diagnostics(model: ArmatureModel, movement: MovementDef,
                          frame: float = 0.0) -> str:
    """Describe image-space geometry without modifying the render transform.

    Cropping by the atlas is already undone by extract_sprite(). Thus, the
    normalized anchor must be applied to the restored *originalSize*. The
    ExportJson texture width/height must not independently shift that anchor.
    """
    lines = [f'アーマチュア: {model.name} / 動作: {movement.name} / フレーム: {frame:g}',
             '基準点: アトラスで復元した元画像サイズ × texture_data の pX / pY',
             'JSON の width/height は寸法比較用であり、位置オフセットには使用しません。', '']
    for part in compose_pose(model, movement, frame):
        source = part.image
        if source is None:
            lines.append(f'{part.bone_name} / {part.image_name}: 画像未検出')
            continue
        alpha_bounds = source.getchannel('A').getbbox()
        # Cocos local origin is bottom-left; alpha bounding box uses top-left.
        ax = source.width * part.texture.pivot_x
        ay = source.height * (1.0 - part.texture.pivot_y)
        if alpha_bounds:
            center_x = (alpha_bounds[0] + alpha_bounds[2]) / 2.0 - ax
            center_y = ay - (alpha_bounds[1] + alpha_bounds[3]) / 2.0
            delta = f'可視領域中心 - 基準点: ({center_x:+.2f}, {center_y:+.2f}) px'
        else:
            delta = '可視領域なし'
        world_x, world_y = matrix_apply(part.matrix, 0, 0)
        lines.append(
            f'{part.bone_name} / {part.image_name}: '
            f'アトラス元寸法={source.width}x{source.height}, '
            f'JSON寸法={part.texture.width}x{part.texture.height}, '
            f'アンカー=({part.texture.pivot_x:g},{part.texture.pivot_y:g}), '
            f'基準点ワールド座標=({world_x:.2f},{world_y:.2f}), {delta}'
        )
    return '\n'.join(lines)


def pose_bounds(model: ArmatureModel, movement: MovementDef) -> tuple[float,float,float,float]:
    # Stable camera framing while scrubbing an animation. Sample key frames plus
    # intermediate frames, without allocating/rendering any bitmap.
    positions: set[int] = {0, max(0,movement.duration-1)}
    for timeline in movement.timelines.values():
        positions.update(int(_numeric(frame,'fi')) for frame in timeline)
    for k in range(0,movement.duration, max(1,movement.duration//50)):
        positions.add(k)
    from itertools import islice
    from server import scene_logic

    sprites = (
        (sprite.matrix, sprite_size(sprite), (sprite.texture.pivot_x, sprite.texture.pivot_y))
        for frame in sorted(positions) if 0 <= frame < movement.duration
        for sprite in compose_pose(model, movement, frame)
    )
    x0 = y0 = -16.0
    x1 = y1 = 16.0
    while batch := list(islice(sprites, 2048)):
        min_x, min_y, max_x, max_y = scene_logic.call('animation-sprite-bounds', batch)
        x0, y0 = min(x0, min_x), min(y0, min_y)
        x1, y1 = max(x1, max_x), max(y1, max_y)
    return (x0-CANVAS_PADDING,y0-CANVAS_PADDING,x1+CANVAS_PADDING,y1+CANVAS_PADDING)


def _screen(m: tuple[float,...], w: int, h: int, scale: float,
            camera: tuple[float,float], flip_screen_y: bool = False) -> tuple[float,...]:
    """Map armature coordinates to Pillow's Y-down screen coordinates.

    Normal Cocos Y-up mode negates the entire Y row. The alternate
    flip_screen_y mode reverses that output Y direction, including all
    sprite positions and polygon overlays, independently from texture UVs.
    """
    a,b,c,d,x,y=m
    y_direction = 1.0 if flip_screen_y else -1.0
    return (scale*a, y_direction*scale*b, scale*c, y_direction*scale*d,
            (w/2 + scale*(x-camera[0])),
            (h/2 + y_direction*scale*(y-camera[1])))



def sprite_pixel_to_screen(item: PlacedSprite, width: int, height: int,
                           scale: float, camera: tuple[float, float],
                           flip_uv_y: bool = False, flip_screen_y: bool = False,
                           flip_uv_x: bool = False) -> tuple[float, ...]:
    """One canonical pixel-to-screen matrix, shared by CPU and GPU renderers."""
    if item.image is None:
        raise ValueError('スプライト画像がありません')
    src = item.image
    tex = item.texture
    render_width, render_height = sprite_size(item)
    u = render_width / src.width
    v = render_height / src.height
    texture_scale_x = -u if flip_uv_x else u
    texture_origin_x = (1.0 - tex.pivot_x) * render_width if flip_uv_x else -tex.pivot_x * render_width
    if flip_uv_y:
        texture_scale_y = v
        texture_origin_y = -tex.pivot_y * render_height
    else:
        texture_scale_y = -v
        texture_origin_y = (1.0 - tex.pivot_y) * render_height
    to_bone = (texture_scale_x, 0.0, 0.0, texture_scale_y,
               texture_origin_x, texture_origin_y)
    return _screen(matrix_mul(item.matrix, to_bone), width, height,
                   scale, camera, flip_screen_y)

def _tint_image(image: Image.Image, color: tuple[int, int, int, int]) -> Image.Image:
    """Modulate straight RGBA channels; the source image is never mutated."""
    if color == COLOR_WHITE:
        return image
    channels = image.split()
    return Image.merge('RGBA', tuple(
        ch.point([int((i * factor + 127) // 255) for i in range(256)])
        if factor != 255 else ch
        for ch, factor in zip(channels, color)))


def _cpu_blend_factor(code: int, channel: int,
                      src: tuple[Image.Image, ...],
                      dst: tuple[Image.Image, ...]) -> Image.Image:
    """8-bit representation of OpenGL's per-channel blend factors."""
    from PIL import ImageChops
    if code == 0:
        return Image.new('L', src[0].size, 0)
    if code == 1:
        return Image.new('L', src[0].size, 255)
    if code in (768, 769):
        v = src[channel]
        return ImageChops.invert(v) if code == 769 else v
    if code in (774, 775):
        v = dst[channel]
        return ImageChops.invert(v) if code == 775 else v
    if code in (770, 771):
        v = src[3]
        return ImageChops.invert(v) if code == 771 else v
    if code in (772, 773):
        v = dst[3]
        return ImageChops.invert(v) if code == 773 else v
    if code == 776 and channel != 3:
        return ImageChops.darker(src[3], ImageChops.invert(dst[3]))
    if code == 776 and channel == 3:
        return Image.new('L', src[0].size, 255)
    raise ValueError(f'ブレンド係数が不正です: {code}')


def blend_rgba_region(destination: Image.Image, source: Image.Image,
                      blend: tuple[int, int]) -> Image.Image:
    """Compose a sprite crop with GL_FUNC_ADD factor rules, using Pillow only.

    Source ONE denotes premultiplied input, so premultiply the straight PIL
    pixels in the CPU path (the GPU shader does exactly the same).
    """
    if destination.size != source.size:
        raise ValueError('ブレンド画像の寸法が異なります')
    if blend == BLEND_DEFAULT or blend == (1, 771):
        # Correct straight-alpha source-over for a transparent PNG surface.
        out = destination.copy()
        out.alpha_composite(source)
        return out
    ss = source.split()
    dd = destination.split()
    if blend[0] == 1:
        ss = tuple(ImageChops.multiply(ss[i], ss[3]) if i < 3 else ss[i]
                   for i in range(4))
    out = []
    for channel in range(4):
        sf = _cpu_blend_factor(blend[0], channel, ss, dd)
        df = _cpu_blend_factor(blend[1], channel, ss, dd)
        sc = ImageChops.multiply(ss[channel], sf)
        dc = ImageChops.multiply(dd[channel], df)
        out.append(ImageChops.add(sc, dc))
    return Image.merge('RGBA', tuple(out))


def _draw_affine_sprite(target: Image.Image, item: PlacedSprite,
                        scale: float, camera: tuple[float,float],
                        flip_uv_y: bool = False,
                        flip_screen_y: bool = False,
                        flip_uv_x: bool = False) -> None:
    if item.image is None:
        return
    tw, th = target.size
    src = item.image
    a, b, c, d, tx, ty = sprite_pixel_to_screen(
        item, tw, th, scale, camera, flip_uv_y, flip_screen_y,
        flip_uv_x)
    det = a*d-b*c
    if abs(det) < 1e-10:
        return
    polygon = [(a*x+c*y+tx,b*x+d*y+ty) for x,y in
               ((0,0),(src.width,0),(src.width,src.height),(0,src.height))]
    x0=max(0,math.floor(min(x for x,_ in polygon)) - 1)
    y0=max(0,math.floor(min(y for _,y in polygon)) - 1)
    x1=min(tw,math.ceil(max(x for x,_ in polygon)) + 1)
    y1=min(th,math.ceil(max(y for _,y in polygon)) + 1)
    if x0>=x1 or y0>=y1:
        return
    aa=d/det; bb=-c/det; dd=-b/det; ee=a/det
    # Pillow inverse mapping: output-to-source (source x, source y).
    coeffs=(aa,bb,-aa*tx-bb*ty+aa*x0+bb*y0,
            dd,ee,-dd*tx-ee*ty+dd*x0+ee*y0)
    small = src.transform((x1-x0,y1-y0), IMAGE_TRANSFORM_AFFINE,
                          coeffs, resample=RESAMPLE_BICUBIC)
    small = _tint_image(small, item.tint)
    if item.blend == BLEND_DEFAULT or item.blend == (1, 771):
        target.alpha_composite(small, (x0, y0))
    else:
        from PIL import ImageDraw
        old = target.crop((x0, y0, x1, y1))
        result = blend_rgba_region(old, small, item.blend)
        # Outside the transformed sprite quad must remain untouched even for
        # blend functions whose destination factor is zero.
        mask = Image.new('L', old.size, 0)
        ImageDraw.Draw(mask).polygon([(int(round(x - x0)), int(round(y - y0)))
                                     for x, y in polygon], fill=255)
        target.paste(result, (x0, y0), mask)


def render_armature(model: ArmatureModel, movement: MovementDef, frame: float,
                    width: int, height: int, scale: float, camera: tuple[float,float],
                    show_bounds: bool = False, selected: Optional[str] = None,
                    hidden: frozenset[str] = frozenset(),
                    flip_uv_y: bool = False,
                    flip_screen_y: bool = False,
                    flip_uv_x: bool = False,
                    hair_layer: str = 'original',
                    opaque_background: bool = False, *,
                    bone_draws: Mapping[str, ArmatureRasterDraw] | None = None) -> tuple[Image.Image,list[tuple[str,list[tuple[float,float]]]]]:
    if width<=0 or height<=0 or width*height>RENDER_PIXEL_LIMIT:
        raise ValueError('描画領域のサイズが上限を超えています')
    # Opaque GUI output matches the GPU framebuffer for additive sprites.
    # PNG export preserves the transparent background by default.
    bg = CANVAS_BACKGROUND + (255,) if opaque_background else (0,0,0,0)
    output = Image.new('RGBA', (width,height), bg)
    placed = (compose_pose(model, movement, frame, hidden, hair_layer)
              if bone_draws is None else _compose_pose_uncached(
                  model, movement, frame, hidden, hair_layer, bone_draws=bone_draws))
    polys = []
    for item in placed:
        _draw_affine_sprite(output,item,scale,camera,
                            flip_uv_y=flip_uv_y,flip_screen_y=flip_screen_y,
                            flip_uv_x=flip_uv_x)
    overlay = ImageDraw.Draw(output,'RGBA')
    y_direction = 1.0 if flip_screen_y else -1.0
    for item in placed:
        poly = [(width/2 + (x-camera[0])*scale,
                 height/2 + y_direction*(y-camera[1])*scale) for x,y in image_polygon(item)]
        polys.append((item.bone_name,poly))
        if show_bounds or selected==item.bone_name:
            color = SELECTION_COLOR if selected==item.bone_name else (MISSING_COLOR if item.image is None else CORNERS_COLOR)
            overlay.line(poly+[poly[0]], fill=color, width=3 if selected==item.bone_name else 1)
            if show_bounds or selected==item.bone_name:
                cx=sum(p[0] for p in poly)/4
                cy=sum(p[1] for p in poly)/4
                overlay.text((cx+4,cy+4),item.bone_name,fill=color)
    return output, polys


# ---- GPU implementation (included in this file; no sidecar .py needed) ----
"""Integrated ModernGL renderer for the standalone viewer.

The caller owns pose evaluation and the Tk window. This module draws sprite
quadrilaterals using OpenGL, not Pillow's per-sprite affine rasterization.
The framebuffer is read back for Tkinter display (the unavoidable CPU copy in
this mixed Tk/GL design). The static atlas sprites are uploaded only once.
Requires moderngl 5.8+ and a working OpenGL 3.3 context.
"""

from collections import OrderedDict
from struct import pack
from typing import Any, Callable, Iterable, Optional

from PIL import Image

# Distinct cap from Pillow atlas validation; bounds the GPU upload cache.
MAX_GPU_CACHE_BYTES = 256 * 1024 * 1024
MAX_GPU_VIEW_PIXELS = 12_000_000
RGBA_COMPONENTS = 4
CANVAS_BACKGROUND = (36, 40, 51)

VERTEX_SHADER = '''#version 330
in vec2 in_position;
in vec2 in_uv;
out vec2 uv;
void main() {
    gl_Position = vec4(in_position, 0.0, 1.0);
    uv = in_uv;
}
'''
FRAGMENT_SHADER = '''#version 330
uniform sampler2D tex;
uniform vec4 sprite_color;
uniform bool premultiply_source;
in vec2 uv;
out vec4 output_color;
void main() {
    vec4 texel = texture(tex, uv) * sprite_color;
    if (premultiply_source) {
        texel.rgb *= texel.a;
    }
    output_color = texel;
}
'''


def quad_vertices(affine: tuple[float, ...], width: int, height: int,
                  viewport_width: int, viewport_height: int) -> bytes:
    """Create OpenGL NDC vertices from Pillow-screen (x right, y down).

    Sprite UV row 0 is the first PIL image row. Raw top-to-bottom PIL rows are
    uploaded as OpenGL data; OpenGL's v=0 accesses that first supplied row.
    """
    a, b, c, d, tx, ty = affine
    vertices = []
    for px, py, u, v in (
        (0.0, 0.0, 0.0, 0.0),
        (float(width), 0.0, 1.0, 0.0),
        (0.0, float(height), 0.0, 1.0),
        (float(width), float(height), 1.0, 1.0),
    ):
        sx = a * px + c * py + tx
        sy = b * px + d * py + ty
        vertices.extend((2.0 * sx / viewport_width - 1.0,
                         1.0 - 2.0 * sy / viewport_height, u, v))
    return pack('16f', *vertices)


class GPUArmatureRenderer:
    """ModernGL off-screen renderer; all GL calls must run on one GUI thread."""

    def __init__(self, max_cache_bytes: int = MAX_GPU_CACHE_BYTES) -> None:
        try:
            import moderngl
        except ImportError as exc:
            raise RuntimeError('ModernGL がありません。pip install moderngl を実行してください。') from exc
        self.gl = moderngl
        self.ctx = moderngl.create_standalone_context(require=330)
        self.program = self.ctx.program(vertex_shader=VERTEX_SHADER,
                                        fragment_shader=FRAGMENT_SHADER)
        self.program['tex'].value = 0
        self.program['sprite_color'].value = (1.0, 1.0, 1.0, 1.0)
        self.program['premultiply_source'].value = False
        self.vertex_buffer = self.ctx.buffer(reserve=16 * 4, dynamic=True)
        self.vao = self.ctx.vertex_array(
            self.program, [(self.vertex_buffer, '2f 2f', 'in_position', 'in_uv')]
        )
        self.ctx.enable(moderngl.BLEND)
        # The blend function is reconfigured per sprite from Cocos Studio keys.
        self.ctx.blend_func = (moderngl.SRC_ALPHA, moderngl.ONE_MINUS_SRC_ALPHA)
        self._current_blend = BLEND_DEFAULT
        self._gpu_textures: OrderedDict[tuple[str, int], tuple[Any, int]] = OrderedDict()
        self._gpu_bytes = 0
        self._cache_limit = max(4 * 1024 * 1024, int(max_cache_bytes))
        self._render_texture: Optional[Any] = None
        self._framebuffer: Optional[Any] = None
        self._viewport_size = (0, 0)
        self._closed = False

    @property
    def cached_textures(self) -> int:
        return len(self._gpu_textures)

    def clear_textures(self) -> None:
        for texture, _size in self._gpu_textures.values():
            texture.release()
        self._gpu_textures.clear()
        self._gpu_bytes = 0

    def _texture_for(self, name: str, image: Image.Image) -> Any:
        key = (name, id(image))
        entry = self._gpu_textures.get(key)
        if entry is not None:
            self._gpu_textures.move_to_end(key)
            return entry[0]
        size_bytes = image.width * image.height * RGBA_COMPONENTS
        if size_bytes > self._cache_limit:
            raise ValueError(f'GPU キャッシュの制限を超える画像です: {name}')
        while self._gpu_textures and self._gpu_bytes + size_bytes > self._cache_limit:
            _, (expired, allocated) = self._gpu_textures.popitem(last=False)
            expired.release()
            self._gpu_bytes -= allocated
        texture = self.ctx.texture((image.width, image.height), RGBA_COMPONENTS,
                                   image.convert('RGBA').tobytes())
        texture.filter = (self.gl.LINEAR, self.gl.LINEAR)
        texture.repeat_x = False
        texture.repeat_y = False
        self._gpu_textures[key] = (texture, size_bytes)
        self._gpu_bytes += size_bytes
        return texture

    def _resize_viewport(self, width: int, height: int) -> None:
        if self._viewport_size == (width, height):
            return
        if self._framebuffer is not None:
            self._framebuffer.release()
            self._framebuffer = None
        if self._render_texture is not None:
            self._render_texture.release()
            self._render_texture = None
        self._render_texture = self.ctx.texture((width, height), RGBA_COMPONENTS)
        self._render_texture.filter = (self.gl.NEAREST, self.gl.NEAREST)
        self._framebuffer = self.ctx.framebuffer(color_attachments=[self._render_texture])
        self._viewport_size = (width, height)

    def render(self, items: Iterable[Any], width: int, height: int,
               transform: Callable[[Any, int, int], tuple[float, ...]],
               *, transparent_background: bool = False) -> Image.Image:
        """Draw sprites in their supplied Z order using a CPU-defined affine.

        `transform(item, w, h)` supplies the exact same sprite-pixel-to-screen
        affine as the Pillow renderer. GPU does projection and sampling.
        """
        if self._closed:
            raise RuntimeError('GPU レンダラーは解放済みです')
        if width <= 0 or height <= 0 or width * height > MAX_GPU_VIEW_PIXELS:
            raise ValueError('GPU 描画サイズが範囲外です')
        self._resize_viewport(width, height)
        framebuffer = self._framebuffer
        framebuffer.use()
        if transparent_background:
            framebuffer.clear(0.0, 0.0, 0.0, 0.0)
        else:
            r, g, b = CANVAS_BACKGROUND
            framebuffer.clear(r / 255.0, g / 255.0, b / 255.0, 1.0)
        # An RGBA image displayed by Tk requires straight alpha. The GPU uses
        # a premultiplied RGB framebuffer and unpremultiplies on readback.
        self._current_blend = None
        self.ctx.blend_func = (self.gl.SRC_ALPHA, self.gl.ONE_MINUS_SRC_ALPHA)
        for item in items:
            sprite = item.image
            if sprite is None:
                continue
            affine = transform(item, width, height)
            a, b, c, d, _, _ = affine
            if abs(a * d - b * c) < 1e-10:
                continue
            pair = item.blend
            if pair[0] == 776 or pair[1] == 776:
                raise ValueError('ModernGL は SRC_ALPHA_SATURATE を扱えないため CPU 描画へ切り替えます')
            if pair != self._current_blend:
                src_factor = getattr(self.gl, BLEND_FACTOR_NAMES[pair[0]])
                dst_factor = getattr(self.gl, BLEND_FACTOR_NAMES[pair[1]])
                if transparent_background:
                    # Independent alpha blending keeps coverage independent of
                    # the source's RGB blend mode (especially for semitransparent art).
                    self.ctx.blend_func = (src_factor, dst_factor,
                                           self.gl.ONE, self.gl.ONE_MINUS_SRC_ALPHA)
                else:
                    self.ctx.blend_func = (src_factor, dst_factor)
                self._current_blend = pair
            self.program['sprite_color'].value = tuple(v / 255.0 for v in item.tint)
            self.program['premultiply_source'].value = pair[0] == 1
            texture = self._texture_for(item.image_name, sprite)
            self.vertex_buffer.write(quad_vertices(affine, sprite.width, sprite.height,
                                                   width, height))
            texture.use(location=0)
            self.vao.render(mode=self.gl.TRIANGLE_STRIP, vertices=4)
        # Readback is required by Tk PhotoImage. OpenGL bytes begin at bottom.
        pixels = framebuffer.read(components=RGBA_COMPONENTS, alignment=1)
        transpose = getattr(Image, 'Transpose', Image)
        image = Image.frombytes('RGBA', (width, height), pixels).transpose(transpose.FLIP_TOP_BOTTOM)
        if transparent_background:
            # This copy only converts framebuffer pixels for Tk's straight-alpha
            # PhotoImage; all sprites were transformed/blended on the GPU.
            import numpy as np
            rgba = np.array(image, dtype=np.uint8, copy=True)
            alpha = rgba[:, :, 3].astype(np.uint16)
            nonzero = alpha > 0
            # Do not divide by zero or leak RGB from fully transparent pixels.
            for channel in range(3):
                value = rgba[:, :, channel].astype(np.uint32)
                rgba[:, :, channel] = np.where(
                    nonzero, np.minimum(255, (value * 255 + alpha // 2) // np.maximum(1, alpha)), 0
                ).astype(np.uint8)
            image = Image.fromarray(rgba, mode='RGBA')
        return image

    def close(self) -> None:
        if self._closed:
            return
        self._closed = True
        self.clear_textures()
        if self._framebuffer is not None:
            self._framebuffer.release()
        if self._render_texture is not None:
            self._render_texture.release()
        self.vao.release()
        self.vertex_buffer.release()
        self.program.release()
        self.ctx.release()


# UI-family ExportJson parsing and drawing, adapted from scene_ui_editor.
UI_DEFAULT_FPS = 60.0
UI_MAX_WIDGETS = 1000
UI_MAX_RENDER_PIXELS = 7_000_000

def _ui_checked_float(value: Any, name: str, *, min_value: float = -(2**31),
                      max_value: float = 2**31) -> float:
    number = _as_real(value, name)
    if not min_value <= number <= max_value:
        raise ValueError(f'{name}: 数値が有効範囲外です')
    return number


@dataclass(frozen=True)
class UIAction:
    name: str
    duration: int
    loop: bool
    fps: float
    tracks: dict[str, tuple[dict[str, Any], ...]]


@dataclass
class UIAnimationModel:
    json_path: Path
    width: int
    height: int
    widget_tree: dict[str, Any]
    movements: tuple[UIAction, ...]
    sprites: dict[str, Image.Image]
    warnings: list[str] = field(default_factory=list)
    missing_sprite_names: set[str] = field(default_factory=set)
    ambiguous_atlas_names: set[str] = field(default_factory=set)
    loose_paths: dict[str, Optional[Path]] = field(default_factory=dict)
    ambiguous_loose_names: set[str] = field(default_factory=set)
    loaded_plists: tuple[Path, ...] = ()
    loaded_images: tuple[Path, ...] = ()


def parse_ui_export(path: Path, root: dict[str, Any]) -> UIAnimationModel:
    """Read Cocos Studio 2.x UI exports without relying on armature_data."""
    tree = root.get('widgetTree')
    if not isinstance(tree, dict):
        raise ValueError('widgetTree オブジェクトが必要です。')
    width = int(_ui_checked_float(root.get('designWidth', 1280), 'designWidth', min_value=1, max_value=8192))
    height = int(_ui_checked_float(root.get('designHeight', 720), 'designHeight', min_value=1, max_value=8192))
    if width * height > UI_MAX_RENDER_PIXELS:
        raise ValueError('UI の設計サイズが大きすぎます。')
    animation = root.get('animation')
    actions = animation.get('actionlist', []) if isinstance(animation, dict) else []
    if not isinstance(actions, list) or len(actions) > 256:
        raise ValueError('animation.actionlist の形式または件数が不正です。')
    movements: list[UIAction] = []
    names: set[str] = set()
    for index, action in enumerate(actions):
        if not isinstance(action, dict):
            continue
        base_name = str(action.get('name') or f'action_{index + 1}')
        name = base_name
        counter = 2
        while name in names:
            name = f'{base_name}_{counter}'
            counter += 1
        names.add(name)
        unit_time = _ui_checked_float(action.get('unittime', 1 / UI_DEFAULT_FPS), 'unittime',
                                  min_value=1 / 240, max_value=60)
        nodes = action.get('actionnodelist', [])
        if not isinstance(nodes, list) or len(nodes) > UI_MAX_WIDGETS * 10:
            raise ValueError('actionnodelist が不正です。')
        tracks: dict[str, tuple[dict[str, Any], ...]] = {}
        duration = 1
        for node in nodes:
            if not isinstance(node, dict):
                continue
            raw_frames = node.get('actionframelist', [])
            if not isinstance(raw_frames, list) or len(raw_frames) > MOVEMENT_FRAME_LIMIT:
                raise ValueError('actionframelist が不正です。')
            frames: list[dict[str, Any]] = []
            for frame in raw_frames:
                if not isinstance(frame, dict):
                    continue
                position = int(_ui_checked_float(frame.get('frameid', 0), 'frameid', min_value=0, max_value=MOVEMENT_FRAME_LIMIT))
                frames.append({**frame, 'frameid': position})
                duration = max(duration, position + 1)
            frames.sort(key=lambda f: f['frameid'])
            identifiers = []
            if node.get('name') is not None:
                identifiers.append(str(node['name']))
            if node.get('ActionTag') is not None:
                identifiers.append(f"tag:{node['ActionTag']}")
            for identifier in identifiers:
                if identifier:
                    tracks[identifier] = tuple(frames)
        movements.append(UIAction(name, duration, bool(action.get('loop', False)),
                                  1.0 / unit_time, tracks))
    if not movements:
        movements.append(UIAction('default', 1, False, UI_DEFAULT_FPS, {}))
    model = UIAnimationModel(path, width, height, tree, tuple(movements), {})
    _load_ui_textures(model, root)
    return model


def load_animation_file(path: Path) -> Any:
    """Dispatch both supported ExportJson families, with a clear unsupported-format error."""
    path = path.resolve()
    root = read_exportjson_document(path)
    if classify_document(root) == 'armature':
        model = _parse_armature(path, root)
        resolve_armature_images(model)
        return model
    return parse_ui_export(path, root)


def _load_ui_textures(model: UIAnimationModel, root: dict[str, Any]) -> None:
    """Resolve listed atlas pages; absent PNGs produce visible diagnostic placeholders."""
    sources = root.get('textures', [])
    if not isinstance(sources, list):
        sources = []
    if len(sources) > 128:
        raise ValueError('textures の件数が上限を超えています。')
    atlas_loaded = False
    loaded_plists: list[Path] = []
    loaded_images: list[Path] = []
    sprite_pages: list[list[str]] = []
    seen_plists: set[Path] = set()
    sources = [name for name in sources if isinstance(name, str) and name.casefold().endswith('.plist')]
    paths = resolve_dependencies(model.json_path.parent, sources, warnings=model.warnings)
    for name, path in zip(sources, paths):
        if path is None:
            model.warnings.append(f'参照 plist がありません: {name}')
            continue
        if path in seen_plists:
            continue
        seen_plists.add(path)
        loaded_plists.append(path)
        page_names: list[str] = []
        try:
            atlas = load_atlas(path)
            loaded_images.append(atlas.texture_path)
            atlas_loaded = True
            model.warnings.extend(atlas.warnings[:20])
            page_names = [_normal_name(frame.name) for frame in atlas.frames]
            for frame in atlas.frames:
                image = extract_sprite(atlas.image, frame)
                model.sprites.setdefault(frame.name.casefold(), image)
                model.sprites.setdefault(Path(frame.name).stem.casefold(), image)
        except (OSError, ValueError, plistlib.InvalidFileException) as exc:
            model.warnings.append(f'{name}: {exc}')
            # The metadata still defines sprite dimensions, useful for a missing-image preview.
            try:
                with path.open('rb') as handle:
                    plist_root = load_plist(handle)
                entries, _warnings, _images = _frame_entries(plist_root.get('frames', {}))
                if not page_names:
                    page_names = [_normal_name(sprite_name) for sprite_name, _ in entries]
                for sprite_name, frame in parse_frames(entries):
                    if isinstance(frame, Exception):
                        raise frame
                    # Keep placeholders bounded even for unusually large atlases.
                    iw, ih = min(frame.source_width, 8192), min(frame.source_height, 8192)
                    if iw * ih <= UI_MAX_RENDER_PIXELS:
                        image = _ui_missing_sprite((iw, ih), sprite_name)
                        model.sprites.setdefault(sprite_name.casefold(), image)
                        model.sprites.setdefault(Path(sprite_name).stem.casefold(), image)
            except (OSError, ValueError, TypeError, plistlib.InvalidFileException) as inner:
                model.warnings.append(f'{name} のフレーム情報を解析できません: {inner}')
        sprite_pages.append(page_names)
    model.ambiguous_atlas_names = ambiguous_sprite_names(sprite_pages)
    for name in sorted(model.ambiguous_atlas_names):
        model.warnings.append(f'アトラス: スプライト名が一意ではありません: {name}')
    if not atlas_loaded:
        pngs = root.get('texturesPng', [])
        if isinstance(pngs, list):
            names = [name for name in pngs if isinstance(name, str)]
            paths = resolve_dependencies(model.json_path.parent, names, warnings=model.warnings)
            for name, path in zip(names, paths):
                if path is None:
                    model.warnings.append(f'参照テクスチャ画像がありません: {name}')

    model.loaded_plists = tuple(dict.fromkeys(loaded_plists))
    model.loaded_images = tuple(dict.fromkeys(loaded_images))


def _ui_missing_sprite(size: tuple[int, int], name: str) -> Image.Image:
    img = Image.new('RGBA', size, (102, 39, 39, 42))
    draw = ImageDraw.Draw(img)
    w, h = size
    draw.rectangle((0, 0, w - 1, h - 1), outline=(255, 113, 90, 200), width=2)
    draw.line((0, 0, w - 1, h - 1), fill=(255, 113, 90, 90), width=2)
    draw.line((0, h - 1, w - 1, 0), fill=(255, 113, 90, 90), width=2)
    draw.text((10, 10), 'PNG missing: ' + name[:80], fill=(255, 205, 190, 255))
    return img


def _ui_value(value: Any, default: float = 0.0) -> float:
    try:
        number = float(value)
    except (ValueError, TypeError, OverflowError):
        return default
    return number if math.isfinite(number) else default


def _ui_options(node: dict[str, Any]) -> dict[str, Any]:
    opts = node.get('options')
    return opts if isinstance(opts, dict) else {}


def _ui_image_names(opts: dict[str, Any]):
    for key in ('fileNameData', 'textureData', 'backGroundImageData', 'normalData',
                'pressedData', 'disabledData', 'fileName', 'texture'):
        info = opts.get(key)
        if isinstance(info, dict):
            name = info.get('path')
        elif isinstance(info, str) and info not in ('None', ''):
            name = info
        else:
            continue
        if not isinstance(name, str) or not name or name == 'None':
            continue
        yield name


def _ui_image(model: UIAnimationModel, opts: dict[str, Any]) -> Optional[Image.Image]:
    for name in _ui_image_names(opts):
        norm = name.replace('\\', '/').casefold()
        if _normal_name(name) in model.ambiguous_atlas_names:
            return None
        if norm in model.missing_sprite_names:
            continue
        image = model.sprites.get(norm) or model.sprites.get(Path(norm).name) or model.sprites.get(Path(norm).stem)
        if image is not None:
            return image
        if name not in model.loose_paths:
            resolved, = resolve_dependencies(model.json_path.parent, [name], warnings=model.warnings,
                                             ambiguous=model.ambiguous_loose_names)
            model.loose_paths[name] = resolved
        if name in model.ambiguous_loose_names:
            return None
        resolved = model.loose_paths[name]
        if resolved is not None and resolved.suffix.casefold() in ('.png', '.jpg', '.jpeg'):
            try:
                image = _load_limited_image(resolved)
                model.loaded_images = tuple(dict.fromkeys((*model.loaded_images, resolved)))
                model.sprites[norm] = image
                return image
            except (OSError, ValueError, UnidentifiedImageError):
                pass
    return None


def _widget_raster_track(opts: dict[str, Any], movement: UIAction) -> dict:
    name = str(opts.get('name', ''))
    tag = str(opts.get('actiontag', ''))
    track = movement.tracks.get(name) or movement.tracks.get('tag:' + tag) or []
    fields = ('positionx', 'positiony', 'scalex', 'scaley', 'rotation', 'opacity')
    defaults = (0, 0, 1, 1, 0, 255)
    options = ('x', 'y', 'scaleX', 'scaleY', 'rotation', 'opacity')

    def visible(value: Any) -> bool:
        return str(value).lower() not in ('false', '0')

    def key(item: dict[str, Any]) -> dict:
        values = [_ui_value(item.get(field), float('nan')) for field in fields]
        return {
            'frame': item['frameid'],
            'values': [value if math.isfinite(value) else None for value in values],
            'present': [field in item for field in fields],
            'visible': visible(item['visible']) if 'visible' in item else None,
            'linear': _ui_value(item.get('tweenType')) == 0,
        }

    return {
        'base': [_ui_value(opts.get(field), default)
                 for field, default in zip(options, defaults)],
        'visible': visible(opts.get('visible', True)),
        'keys': [key(item) for item in track],
    }


def _ui_font(font_size: int) -> Any:
    from PIL import ImageFont
    size = max(8, min(font_size, 96))
    try:
        return ImageFont.truetype('DejaVuSans.ttf', size)
    except OSError:
        return ImageFont.load_default()


@dataclass
class WidgetRasterNode:
    options: dict[str, Any]
    classname: str
    geometry: dict[str, Any]
    loading_fraction: float | None


def _widget_raster_entries(model: UIAnimationModel):
    pending = [(model.widget_tree, None)]
    visited = index = 0
    while pending and visited < UI_MAX_WIDGETS * 10:
        node, parent = pending.pop()
        if not isinstance(node, dict):
            continue
        visited += 1
        opts = _ui_options(node)
        if not opts:
            continue
        yield node, opts, parent
        children = node.get('children')
        if isinstance(children, list):
            ordered = sorted((child for child in children if isinstance(child, dict)),
                             key=lambda child: _ui_value(_ui_options(child).get('ZOrder')))
            pending.extend((child, index) for child in reversed(ordered))
        index += 1


def resolve_widget_raster_paths(model: UIAnimationModel) -> None:
    # Resolve paths before fingerprinting. Loose images still decode on demand.
    names = {}
    for node, opts, _ in _widget_raster_entries(model):
        if node.get('classname') in ('Panel', 'Label'):
            continue
        for name in _ui_image_names(opts):
            norm = name.replace('\\', '/').casefold()
            if _normal_name(name) in model.ambiguous_atlas_names:
                break
            if norm in model.missing_sprite_names:
                continue
            if any(key in model.sprites for key in (norm, Path(norm).name, Path(norm).stem)):
                break
            names.setdefault(name, None)
    if names:
        paths = resolve_dependencies(model.json_path.parent, list(names), warnings=model.warnings,
                                     ambiguous=model.ambiguous_loose_names)
        model.loose_paths.update(zip(names, paths))


def widget_raster_nodes(model: UIAnimationModel) -> list[WidgetRasterNode]:
    nodes = []
    for node, opts, parent in _widget_raster_entries(model):
        classname = str(node.get('classname', ''))
        width = max(1, _ui_value(opts.get('width'), 1))
        height = max(1, _ui_value(opts.get('height'), 1))
        fraction = None
        if classname == 'LoadingBar' and _ui_image(model, opts) is not None:
            # A loading bar contributes only its visible width to the child anchor.
            fraction = min(100, max(0, _ui_value(opts.get('percent'), 100))) / 100
            width *= fraction
        geometry = {
            'size': [width, height],
            'anchor': [_ui_value(opts.get('anchorPointX'), .5),
                       _ui_value(opts.get('anchorPointY'), .5)],
            'children': [],
        }
        if parent is not None:
            nodes[parent].geometry['children'].append(len(nodes))
        nodes.append(WidgetRasterNode(opts, classname, geometry, fraction))
    return nodes


def widget_raster_tracks(nodes: list[WidgetRasterNode], movement: UIAction) -> list[dict]:
    return [_widget_raster_track(node.options, movement) for node in nodes]


def _widget_raster_image(model: UIAnimationModel, node: WidgetRasterNode) -> Image.Image | None:
    opts = node.options
    if node.classname == 'Panel':
        return None
    if node.classname != 'Label':
        return _ui_image(model, opts)
    text = str(opts.get('text') or '')
    if not text:
        return None
    width, height = node.geometry['size']
    image = Image.new('RGBA', (max(2, int(width)), max(2, int(height))), (0, 0, 0, 0))
    color = tuple(max(0, min(255, int(_ui_value(opts.get(key), 255))))
                  for key in ('colorR', 'colorG', 'colorB')) + (255,)
    font_size = int(_ui_value(opts.get('fontSize'), 18))
    ImageDraw.Draw(image).text((0, 0), text[:200], fill=color, font=_ui_font(font_size))
    return image


def render_ui_export(model: UIAnimationModel, nodes: list[WidgetRasterNode], pose: list,
                     width: int, height: int, scale: float,
                     camera: tuple[float, float]) -> Image.Image:
    """Rasterize the ordered Widget drawing instructions produced by SceneLogic."""
    if width <= 0 or height <= 0 or width * height > UI_MAX_RENDER_PIXELS:
        raise ValueError('プレビューの描画サイズが上限を超えています。')
    output = Image.new('RGBA', (width, height), (0, 0, 0, 0))
    for index, matrix, opacity in pose:
        if opacity <= 0:
            continue
        node = nodes[index]
        image = _widget_raster_image(model, node)
        if image is None:
            continue
        cropped = node.loading_fraction is not None
        if cropped:
            # Raster crop width = floor(source pixels * visible fraction).
            crop_width = max(1, int(image.width * node.loading_fraction))
            image = image.crop((0, 0, crop_width, image.height))
        try:
            name = str(node.options.get('name', 'widget'))
            nw, nh = node.geometry['size']
            anchor_x, anchor_y = node.geometry['anchor']
            item = PlacedSprite(
                name, '', TextureDef(name, image.width, image.height, anchor_x, anchor_y),
                image, matrix_mul(matrix, (nw / image.width, 0, 0, nh / image.height, 0, 0)),
                _ui_value(node.options.get('ZOrder')), BLEND_DEFAULT,
                (255, 255, 255, max(0, min(255, int(round(opacity * 255))))))
            _draw_affine_sprite(output, item, scale, camera)
        finally:
            if cropped or node.classname == 'Label':
                image.close()
    return output
