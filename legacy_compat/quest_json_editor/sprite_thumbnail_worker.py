#!/usr/bin/env python3
"""Isolated, one-shot ExportJson thumbnail renderer for Quest JSON Editor."""
from __future__ import annotations

import argparse
from pathlib import Path
import sys

from sprite_integration import THUMBNAIL_HEIGHT, THUMBNAIL_WIDTH, thumbnail_from_exportjson


def main() -> int:
    parser = argparse.ArgumentParser(description="Render a local ExportJson thumbnail")
    parser.add_argument("--file", type=Path, required=True)
    parser.add_argument("--png", type=Path, required=True)
    parser.add_argument("--result", type=Path, required=True)
    parser.add_argument("--width", type=int, default=THUMBNAIL_WIDTH)
    parser.add_argument("--height", type=int, default=THUMBNAIL_HEIGHT)
    args = parser.parse_args()
    try:
        image, description = thumbnail_from_exportjson(args.file, args.width, args.height)
        image.save(args.png, format="PNG")
        args.result.write_text(description, encoding="utf-8")
        return 0
    except (ImportError, OSError, ValueError, TypeError, RuntimeError, MemoryError) as exc:
        message = str(exc)
        if isinstance(exc, ImportError):
            message = "Pillowが必要です。python -m pip install -r requirements-preview.txt"
        args.result.write_text(message[:2048], encoding="utf-8")
        return 1


if __name__ == "__main__":
    sys.exit(main())
