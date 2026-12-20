"""Shared compact UTF-8 JSON encoding for newly generated files."""
import json


def compact_json_text(value: object) -> str:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), allow_nan=False)


def compact_json_bytes(value: object) -> bytes:
    return compact_json_text(value).encode("utf-8")
