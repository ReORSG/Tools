"""Shared strict JSON field validation for public auxiliary data."""
def integer(value, low, high):
    return type(value) is int and low <= value <= high


def keys(value, expected, label):
    if type(value) is not dict or set(value) != set(expected):
        raise ValueError(f'{label}: 必須キー・結合キーが一致しません。')
