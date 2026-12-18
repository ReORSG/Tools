"""Adapter to the native public ZIP exporter."""
from __future__ import annotations

import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory
from zipfile import ZipFile

from engines.quest.quest_core import QuestError
from .scene_logic import resolve_native_binary

MANIFEST_NAME = 'game_assets_manifest.json'
DICTIONARY_HASH_NAME = 'asset_dictionary_sha256.json'


def collect(root: Path, *, include_quests=False, include_gacha=False, include_dictionaries=False):
    """Read back native export entries for callers that need an in-memory mapping."""
    with TemporaryDirectory() as directory:
        destination = Path(directory) / 'public.zip'
        export(root, destination, include_quests=include_quests,
               include_gacha=include_gacha, include_dictionaries=include_dictionaries)
        with ZipFile(destination) as archive:
            return {name: archive.read(name) for name in archive.namelist()}


def export(root: Path, destination: Path, **kwargs):
    if destination.suffix.lower() != '.zip':
        raise ValueError('出力先は新規ZIPファイルを指定してください。')
    if destination.exists() or destination.is_symlink():
        raise FileExistsError('既存ファイルは上書きしません。')
    if any(part.casefold() == '.git' for part in destination.resolve().parts):
        raise ValueError('Git管理領域へ出力できません。')
    project = Path(__file__).resolve().parent.parent
    binary = resolve_native_binary('tools-desktop', project / 'desktop/Cargo.toml', 'TOOLS_DESKTOP_BINARY')
    command = [str(binary), '--export-public', str(root), str(destination)]
    for name in ('include_quests', 'include_gacha', 'include_dictionaries'):
        if kwargs.get(name, False):
            command.append('--' + name.replace('_', '-'))
    process = subprocess.run(command, capture_output=True, encoding='utf-8', check=False,
                             creationflags=getattr(subprocess, 'CREATE_NO_WINDOW', 0))
    if process.returncode:
        error = process.stderr.strip() or '公開ZIPの作成に失敗しました。'
        if error.startswith('QUEST_STRUCTURE:'):
            raise QuestError(error.removeprefix('QUEST_STRUCTURE: '))
        raise ValueError(error)
    return int(process.stdout.strip())
