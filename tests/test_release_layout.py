"""Distribution documents and test modules use stable names for in-place updates."""

import pytest
from pathlib import Path
from hashlib import sha256
import re

ROOT = Path(__file__).resolve().parents[1]
DATE_OR_RELEASE = re.compile(r"(?:20\d{6}|_v\d{2,}|_v\d+\.\d+)")


@pytest.mark.release
def test_docs_have_stable_names_and_readme_links_resolve():
    docs = ROOT / 'docs'
    files = list(docs.glob('*.md'))
    assert files
    assert all(not DATE_OR_RELEASE.search(file.name) for file in files)
    readme = (ROOT / 'README.md').read_text(encoding='utf-8')
    for path in ('master_data.md', 'quality_assurance.md', 'migration_audit.md'):
        assert (docs / path).is_file()
        assert f'docs/{path}' in readme
    for reference in re.findall(r'docs/([\w.-]+\.md)', readme):
        assert (docs / reference).is_file(), reference


@pytest.mark.release
def test_regression_test_module_filenames_are_stable():
    modules = sorted((ROOT / 'tests').rglob('test_*.py'))
    assert modules
    seen = {}
    for module in modules:
        assert not DATE_OR_RELEASE.search(module.name), module.name
        digest = sha256(module.read_bytes()).hexdigest()
        assert digest not in seen, f'Duplicate test files: {seen.get(digest)} and {module}'
        seen[digest] = module


@pytest.mark.release
def test_packaging_overwrites_fixed_names_and_excludes_temporary_files(tmp_path):
    from zipfile import ZipFile
    from package_release import create_archive, ARCHIVE_ROOT, DOCS_DIRNAME, SUITE_FILENAME, DOCS_FILENAME

    project = tmp_path / ARCHIVE_ROOT
    (project / DOCS_DIRNAME).mkdir(parents=True)
    (project / DOCS_DIRNAME / 'master_data.md').write_text('現行仕様', encoding='utf-8')
    (project / 'README.md').write_text('updated', encoding='utf-8')
    (project / 'legacy_compat').mkdir()
    (project / 'legacy_compat' / 'old.py').write_text('obsolete')
    (project / 'migrate_scene_resolution.py').write_text('obsolete')
    (project / 'skill_quest_logic.py').write_text('obsolete')
    (project / 'out').mkdir()
    (project / 'out' / 'old.json').write_text('user data', encoding='utf-8')
    (project / '__pycache__').mkdir()
    (project / '__pycache__' / 'old.pyc').write_bytes(b'cache')

    suite = tmp_path / SUITE_FILENAME
    docs = tmp_path / DOCS_FILENAME
    assert create_archive(suite, project, ARCHIVE_ROOT) == 2
    assert create_archive(docs, project / DOCS_DIRNAME, DOCS_DIRNAME) == 1
    with ZipFile(suite) as zipfile:
        assert zipfile.namelist() == [f'{ARCHIVE_ROOT}/README.md', f'{ARCHIVE_ROOT}/docs/master_data.md']
        assert zipfile.testzip() is None

    (project / 'README.md').write_text('new specification', encoding='utf-8')
    create_archive(suite, project, ARCHIVE_ROOT)
    with ZipFile(suite) as zipfile:
        assert zipfile.read(f'{ARCHIVE_ROOT}/README.md') == b'new specification'
        assert len(zipfile.namelist()) == len(set(zipfile.namelist()))

    from server.scene_logic import bundled_path
    from server.preview_wasm import MODULE_PATH

    bridge = tmp_path / 'built-bridge'
    bridge.write_bytes(b'native artifact')
    preview = tmp_path / 'built-preview.wasm'
    preview.write_bytes(b'wasm artifact')
    assert create_archive(suite, project, ARCHIVE_ROOT, bridge=bridge, preview_wasm=preview) == 4
    with ZipFile(suite) as zipfile:
        bundled = f'{ARCHIVE_ROOT}/{bundled_path().as_posix()}'
        assert zipfile.read(bundled) == b'native artifact'
        assert zipfile.getinfo(bundled).external_attr >> 16 == 0o100755
        assert zipfile.read(f'{ARCHIVE_ROOT}/{MODULE_PATH.as_posix()}') == b'wasm artifact'
