"""Opt-in adapter for the existing Python Tools host. No filesystem mutation.

Use the Rust backend only after parity.rs passes against the actual target.
Never silently fall back to the old Python implementation.
"""
from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
from typing import Any

MAX_REQUEST_BYTES = 32 * 1024 * 1024
TIMEOUT_SECONDS = 60
BINARY_NAME = "tools-core.exe" if os.name == "nt" else "tools-core"


def invoke(operation: str, data: dict[str, Any], *, binary: Path | None = None) -> Any:
    if binary is None:
        binary = Path(__file__).resolve().parents[1] / "target" / "release" / BINARY_NAME
    binary = binary.resolve(strict=True)
    if not binary.is_file():
        raise ValueError("Rust実行ファイルがありません。cargo build --releaseを実行してください。")
    payload = json.dumps(
        {"operation": operation, "input": data},
        ensure_ascii=False,
        allow_nan=False,
        separators=(",", ":"),
    ).encode("utf-8")
    if len(payload) > MAX_REQUEST_BYTES:
        raise ValueError("Rust処理の入力サイズ上限を超えています。")
    result = subprocess.run(
        [str(binary)],
        input=payload,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=TIMEOUT_SECONDS,
        check=False,
        shell=False,
    )
    try:
        reply = json.loads(result.stdout.decode("utf-8"))
    except (UnicodeError, ValueError) as error:
        raise RuntimeError("Rust処理から正しいJSON応答を取得できません。") from error
    if not isinstance(reply, dict):
        raise RuntimeError("Rust応答の形式が不正です。")
    if result.returncode == 0 and reply.get("ok") is True and "data" in reply:
        return reply["data"]
    if reply.get("ok") is False and isinstance(reply.get("error"), str):
        raise ValueError(reply["error"])
    raise RuntimeError("Rust処理が正常終了しませんでした。")
