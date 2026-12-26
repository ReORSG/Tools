"""Decode untrusted WebView query fields and object bodies."""
from __future__ import annotations

def _require(value: bool, message: str) -> None:
    if not value:
        raise ValueError(message)


def _obj(value: object) -> dict:
    _require(isinstance(value, dict), '入力データの形式が不正です。')
    return value


def _q(query: dict[str, list[str]], key: str, default: str = '') -> str:
    values = query.get(key, [])
    _require(len(values) <= 1, 'パラメータが重複しています。')
    return values[0] if values else default


def _integer(value: str, label: str, default: int) -> int:
    if not value:
        return default
    try:
        return int(value)
    except (ValueError, TypeError) as exc:
        raise ValueError(f'{label}には整数を指定してください。') from exc
