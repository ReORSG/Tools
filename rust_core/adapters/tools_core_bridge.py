"""Invoke the standalone Rust authoring logic from the existing Python host."""
from __future__ import annotations

import json
import os
from pathlib import Path
import subprocess
from typing import Any

MAX_REQUEST_BYTES = 32 * 1024 * 1024
TIMEOUT_SECONDS = 60
BINARY_NAME = "tools-core.exe" if os.name == "nt" else "tools-core"
MANIFEST = Path(__file__).resolve().parents[1] / "Cargo.toml"


def invoke(operation: str, data: dict[str, Any], *, binary: Path | None = None) -> Any:
    if binary is None:
        command = ["cargo", "run", "--quiet", "--offline", "--locked", "--manifest-path", str(MANIFEST), "--bin", "tools-core"]
    else:
        binary = binary.resolve(strict=True)
        if not binary.is_file():
            raise ValueError("Rust実行ファイルがありません。cargo build --releaseを実行してください。")
        command = [str(binary)]
    payload = json.dumps(
        {"operation": operation, "input": data},
        ensure_ascii=False,
        allow_nan=False,
        separators=(",", ":"),
    ).encode("utf-8")
    if len(payload) > MAX_REQUEST_BYTES:
        raise ValueError("Rust処理の入力サイズ上限を超えています。")
    result = subprocess.run(
        command,
        input=payload,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=TIMEOUT_SECONDS,
        check=False,
        shell=False,
        cwd=MANIFEST.parent,
        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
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
