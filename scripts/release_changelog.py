"""Validate changelog fragments in the repository."""

import argparse
import json
import re
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
FRAGMENT_DIRECTORY = 'docs/changes'
PLATFORMS = {
    'mac': 'macOS ARM64',
    'mac-intel': 'macOS Intel',
    'windows': 'Windows x64',
    'windows-arm64': 'Windows ARM64',
    'android': 'Android 手机 / 平板',
    'android-large': '车机 / TV ARM64',
    'android-large-armv7': '车机 / TV ARMv7',
    'ios': 'iOS',
    'ohos': 'HarmonyOS NEXT',
    'linux-x64-deb': 'Linux x64 DEB',
    'linux-x64-appimage': 'Linux x64 AppImage',
    'linux-arm64-deb': 'Linux ARM64 DEB',
    'linux-arm64-appimage': 'Linux ARM64 AppImage',
}
CATEGORIES = {'added': '新增', 'changed': '改进', 'fixed': '修复', 'internal': '内部维护'}
SLUG = r'[a-z0-9][a-z0-9-]{0,59}'


def require(condition, message):
    if not condition:
        raise ValueError(message)


def headline(text):
    return (isinstance(text, str) and text == text.strip() and 0 < len(text) <= 120
            and text.isprintable() and len(text.encode()) <= 360 and not any(symbol in text for symbol in '<>`'))


def parse_fragment(name, raw):
    change_id = Path(name).stem
    require(re.fullmatch(SLUG, change_id), f'Invalid changelog fragment name: {name}')
    try:
        fragment = json.loads(raw)
    except json.JSONDecodeError as error:
        raise ValueError(f'Invalid changelog JSON: {name}: {error.msg}') from None
    require(isinstance(fragment, dict) and set(fragment) <= {'summary', 'kind', 'platforms', 'detail', 'pr'},
            f'Invalid changelog fields: {name}')
    kind, platforms = fragment.get('kind'), fragment.get('platforms')
    require(isinstance(kind, str) and kind in CATEGORIES and headline(fragment.get('summary')),
            f'Expected a changelog kind and a plain, one-line summary (max 120 characters): {name}')
    require(isinstance(platforms, list) and platforms and all(isinstance(p, str) for p in platforms)
            and len(set(platforms)) == len(platforms) and (platforms == ['all'] or set(platforms) <= PLATFORMS.keys()),
            f'Expected platform IDs or ["all"]: {name}')
    detail, pr = fragment.get('detail', ''), fragment.get('pr')
    require(isinstance(detail, str) and len(detail) <= 2000 and '\0' not in detail,
            f'Invalid changelog detail: {name}')
    require(pr is None or type(pr) is int and pr > 0, f'Invalid pull request number: {name}')
    return dict(fragment, id=change_id)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', required=True, help='Validate local changelog fragments')
    parser.parse_args()
    files = sorted((ROOT / FRAGMENT_DIRECTORY).glob('*.json'))
    for file in files:
        parse_fragment(file.name, file.read_bytes())
    print(f'Validated {len(files)} changelog fragments')
