"""Test classification and strict release verification."""
from __future__ import annotations

import pytest

CATEGORIES = frozenset({'unit', 'integration', 'browser', 'release'})
SKIPPED = pytest.StashKey[list[str]]()


def pytest_addoption(parser):
    parser.addoption('--require-no-skips', action='store_true', default=False,
                     help='Fail the run if any selected test is skipped (for release verification).')


def pytest_configure(config):
    config.stash[SKIPPED] = []


def pytest_collection_modifyitems(items):
    for item in items:
        if item.path.name == 'test_scene_animation_startup.py':
            marker = pytest.mark.browser if item.name.startswith('test_browser_') else pytest.mark.integration
            item.add_marker(marker)
        elif item.path.name == 'test_public_export.py':
            item.add_marker(pytest.mark.integration)
            item.add_marker(pytest.mark.compatibility)
        elif item.path.name == 'test_audio_gui_unittest.py':
            item.add_marker(pytest.mark.browser)
        elif item.path.name == 'test_tools_core_integration.py':
            item.add_marker(pytest.mark.integration)
        elif item.path.name == 'test_scene_show_existing.py':
            item.add_marker(pytest.mark.integration if item.name.startswith('test_native_') else pytest.mark.unit)
            if item.name == 'test_editor_logic':
                item.add_marker(pytest.mark.node)
        elif (item.path.name == 'test_scene_attached_text.py'
              and item.name == 'test_non_visual_registries_reject_attached_text_even_when_empty'):
            item.add_marker(pytest.mark.unit)
        categories = CATEGORIES.intersection(mark.name for mark in item.iter_markers())
        if len(categories) != 1:
            raise pytest.UsageError(f'{item.nodeid}: expected exactly one primary test category, got {sorted(categories)}')


@pytest.hookimpl(wrapper=True)
def pytest_runtest_makereport(item, call):
    report = yield
    if report.skipped:
        item.config.stash[SKIPPED].append(report.nodeid)
    return report


def pytest_sessionfinish(session, exitstatus):
    if not session.config.getoption('--require-no-skips') or exitstatus != pytest.ExitCode.OK:
        return
    skipped = session.config.stash[SKIPPED]
    if skipped:
        session.exitstatus = pytest.ExitCode.TESTS_FAILED
        reporter = session.config.pluginmanager.get_plugin('terminalreporter')
        if reporter is not None:
            reporter.write_line(f'Release verification failed: {len(skipped)} skipped test reports.', red=True)
