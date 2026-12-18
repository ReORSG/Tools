"""Human-readable structural CSV diagnostics shared by the editors.

Report the actual data rather than merely saying that a file violates a schema.
No CSV content is modified by this module.
"""
from __future__ import annotations


def _value(value: object, limit: int = 90) -> str:
    text = str(value).replace('\r', '\\r').replace('\n', '\\n').replace('\t', '\\t')
    if len(text) > limit:
        text = text[:limit] + '…'
    return f'「{text}」'


def _empty_trailing(values: list[str] | tuple[str, ...], start: int) -> bool:
    """Whitespace-only export padding is not part of the source CSV schema."""
    return all(isinstance(value, str) and not value.strip() for value in values[start:])


def check_header(actual: list[str] | tuple[str, ...],
                 expected: list[str] | tuple[str, ...], label: str) -> None:
    """Require the canonical prefix, but allow empty trailing export columns.

    Spreadsheet exports sometimes include formatted, unused columns. Do not
    accept an extra column containing data or a changed in-schema header.
    """
    count = len(expected)
    if tuple(actual[:count]) == tuple(expected) and len(actual) >= count \
            and _empty_trailing(actual, count):
        return
    problems = []
    if len(actual) < count:
        problems.append(f'ヘッダー列数は{count}列が必要ですが、実際は{len(actual)}列です')
    for index, column in enumerate(expected):
        if index < len(actual) and actual[index] != column:
            problems.append(f'{index + 1}列目: 期待 {_value(column)}、実際 {_value(actual[index])}')
            if len(problems) >= 5:
                break
    if len(actual) < count:
        problems.append('不足している末尾の列: ' + ', '.join(expected[len(actual):]))
    elif len(actual) > count and not _empty_trailing(actual, count):
        extra = [(index + 1, value) for index, value in enumerate(actual[count:], count)
                 if not isinstance(value, str) or value.strip()]
        problems.append('仕様外の列に値があります: ' + ', '.join(
            f'{index}列目={_value(value)}' for index, value in extra[:5]))
    raise ValueError(f'{label} 1行目の形式が違います。' + ' / '.join(problems)
                     + '\n期待する列順: ' + ','.join(expected)
                     + '\n実際の列順: ' + ','.join(actual))


def check_columns(actual: list[str], expected: list[str] | tuple[str, ...],
                  line: int, label: str) -> list[str]:
    """Validate the row and return only its canonical columns.

    Normalization is explicit: the source file is never rewritten on open;
    saving through an editor produces the defined number of CSV columns.
    """
    count = len(expected)
    if len(actual) >= count and _empty_trailing(actual, count):
        return actual[:count]
    details = (f'不足列: {", ".join(expected[len(actual):])}' if len(actual) < count
               else '仕様外の列に値があります: ' + ', '.join(
                   f'{index + 1}列目={_value(value)}'
                   for index, value in enumerate(actual) if index >= count
                   and (not isinstance(value, str) or value.strip())))
    raise ValueError(f'{label} {line}行目: {count}列が必要ですが、'
                     f'実際は{len(actual)}列です。{details}')
