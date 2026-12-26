"""Startup regression tests that do not modify the user's Python environment."""
from pathlib import Path
import subprocess
import sys

import pytest

from launch import ensure_supported_python


ROOT = Path(__file__).resolve().parents[1]


@pytest.mark.release
def test_requirements_use_webview_without_uvicorn():
    requirements = (ROOT / 'requirements.txt').read_text(encoding='utf-8')
    assert any(line.lstrip().startswith('pywebview') for line in requirements.splitlines())
    assert not any(line.lstrip().startswith('uvicorn') for line in requirements.splitlines())


@pytest.mark.integration
def test_missing_dependencies_produce_actionable_message():
    # -S disables site-packages, simulating a clean installation.
    result = subprocess.run(
        [sys.executable, '-S', str(ROOT / 'launch.py'), '--no-browser'],
        capture_output=True, text=True, timeout=10, check=False,
    )
    assert result.returncode != 0
    output = result.stdout + result.stderr
    assert 'setup.bat' in output
    assert 'requirements.txt' in output
    assert 'ModuleNotFoundError' not in output


@pytest.mark.unit
def test_python39_is_rejected_before_webview_import():
    with pytest.raises(SystemExit) as caught:
        ensure_supported_python((3, 9, 21))
    message = str(caught.value)
    assert 'Python 3.9' in message
    assert 'Python 3.11' in message
    assert 'setup.bat' in message
    assert 'py -0p' in message


@pytest.mark.unit
def test_python311_and_newer_are_accepted():
    ensure_supported_python((3, 11, 0))
    ensure_supported_python((3, 13, 0))


@pytest.mark.release
def test_windows_script_starts_native_version_and_preserves_legacy_setup():
    """Static packaging contract for the native launcher and comparison setup."""
    launcher = (ROOT / 'launch.bat').read_text(encoding='utf-8')
    setup = (ROOT / 'setup.bat').read_text(encoding='utf-8')
    assert 'tools-desktop.exe' in launcher
    assert 'target\\native-tools\\bin\\tools-desktop.exe' in launcher
    assert 'cargo run' not in launcher
    assert 'python.exe' not in launcher
    assert 'sys.version_info >= (3, 11)' in setup
    assert 'choice /C YN' in setup
    assert 'ren "%VENV_DIR%" "%BACKUP_NAME%"' in setup
    assert 'py %PY_SELECTOR% -m venv' in setup
    assert ' -m pip install ' in setup and 'requirements.txt' in setup
