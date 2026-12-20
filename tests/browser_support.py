"""Resolve Chromium for browser tests only, without installing anything."""
from functools import lru_cache
import os
from pathlib import Path
import shutil


@lru_cache(maxsize=1)
def chromium_path() -> str | None:
    override = os.environ.get("TEST_CHROMIUM_PATH")
    if override:
        path = Path(override).expanduser()
        if not path.is_file():
            raise ValueError("TEST_CHROMIUM_PATH does not point to a file")
        return str(path.resolve())
    for name in ("chromium", "chromium-browser"):
        if executable := shutil.which(name):
            return executable
    # Windows and other systems can use the Playwright-managed browser.
    try:
        from playwright.sync_api import sync_playwright
    except ImportError:
        return None
    with sync_playwright() as playwright:
        executable = Path(playwright.chromium.executable_path)
        return str(executable) if executable.is_file() else None
