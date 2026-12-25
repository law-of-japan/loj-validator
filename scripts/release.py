#!/usr/bin/env python3
"""Release helpers for .github/workflows/release.yml (Python 3.9+, standard library only).

  release.py check-tag TAG   exit 0 when TAG is v<workspace version>, else print why and exit 2
  release.py notes TAG       print the release notes of TAG (after the same check),
                             with docs/release-notes/TAG.md when there is one
"""

from pathlib import Path
import json
import re
import sys


ROOT = Path(__file__).resolve().parent.parent
REPOSITORY = 'law-of-japan/loj-validator'
SPEC_REPOSITORY = 'law-of-japan/loj-spec'
VERSION = re.compile(r'(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)')
COMMIT = re.compile(r'[0-9a-f]{40}')
# The binaries the workflow attaches, by Rust target (see release.yml).
TARGETS = (
    ('x86_64-unknown-linux-musl', 'Linux x86_64（静的リンク）', ''),
    ('aarch64-apple-darwin', 'macOS arm64', ''),
    ('x86_64-pc-windows-msvc', 'Windows x86_64', '.exe'),
)


def workspace_version(root=ROOT):
    """The version of [workspace.package] in Cargo.toml."""
    section = None
    for line in (root / 'Cargo.toml').read_text(encoding='utf-8').splitlines():
        line = line.strip()
        if line.startswith('['):
            section = line
        elif section == '[workspace.package]':
            match = re.fullmatch(r'version\s*=\s*"([^"]*)"', line)
            if match:
                return match.group(1)
    raise ValueError('Cargo.toml has no [workspace.package] version')


def check_tag(tag, root=ROOT):
    """Return the version of TAG, or raise ValueError when it is not the release tag."""
    version = workspace_version(root)
    if not VERSION.fullmatch(version):
        raise ValueError(f'workspace version {version!r} is not MAJOR.MINOR.PATCH')
    if tag != f'v{version}':
        raise ValueError(f'tag {tag!r} does not match the workspace version (expected v{version})')
    return version


def spec_commit(root, snapshot):
    commit = (root / 'vendor' / snapshot / 'COMMIT').read_text(encoding='utf-8').strip()
    if not COMMIT.fullmatch(commit):
        raise ValueError(f'vendor/{snapshot}/COMMIT is not a commit: {commit!r}')
    return commit


def suites(root=ROOT):
    """The specification versions whose conformance cases the tests run, sorted."""
    found = set()
    for manifest in (root / 'vendor/loj-spec/conformance').rglob('manifest.json'):
        suite = json.loads(manifest.read_bytes()).get('suite')
        if isinstance(suite, str):
            found.add(suite)
    if not found:
        raise ValueError('no conformance suites under vendor/loj-spec/conformance')
    return sorted(found)


def asset_name(version, target, suffix):
    return f'loj-validator-{version}-{target}{suffix}'


def changes(tag, root=ROOT):
    """The lines of docs/release-notes/TAG.md, the changes a reader must know, or none."""
    path = root / 'docs/release-notes' / f'{tag}.md'
    try:
        text = path.read_text(encoding='utf-8').strip()
    except FileNotFoundError:
        return []
    if not text:
        raise ValueError(f'docs/release-notes/{tag}.md is empty')
    return [*text.splitlines(), '']


def notes(tag, root=ROOT):
    version = check_tag(tag, root)
    spec = spec_commit(root, 'loj-spec')
    v1alpha1 = spec_commit(root, 'loj-spec-v1alpha1')
    tree = f'https://github.com/{REPOSITORY}/blob/{tag}'
    lines = [
        f'loj-validator {version}',
        '',
        *changes(tag, root),
        '## 固定している仕様',
        '',
        f'- 次期仕様（既定）: [{SPEC_REPOSITORY}@{spec[:7]}](https://github.com/{SPEC_REPOSITORY}/tree/{spec})（`SPEC_COMMIT` = `{spec}`）',
        f'- v1alpha1（`--profile v1alpha1`）: [{SPEC_REPOSITORY}@{v1alpha1[:7]}](https://github.com/{SPEC_REPOSITORY}/tree/{v1alpha1})（`{v1alpha1}`）',
        '',
        '## 対応する仕様の版',
        '',
        '次の版の適合ケース（固定している仕様のもの）をすべて通しています。',
        '',
        *[f'- `{suite}`' for suite in suites(root)],
        '',
        f'詳細と制限は[次期仕様の実装]({tree}/docs/next-spec-implementation.md)にあります。',
        f'`--format json`の出力の形と互換性の方針は[出力JSONの契約]({tree}/docs/output-contract.md)にあります。',
        '',
        '## 配布物',
        '',
        '| ファイル | 対象 |',
        '|---|---|',
        *[f'| `{asset_name(version, target, suffix)}` | {label}（`{target}`） |' for target, label, suffix in TARGETS],
        '| `SHA256SUMS` | 上のファイルのSHA-256 |',
        '',
        'Rust 1.88.0で`cargo build --release --locked`によりビルドしています。',
        '取得したファイルは、`SHA256SUMS`の値と照合してから使ってください。',
        '',
    ]
    return '\n'.join(lines)


def main(argv):
    if len(argv) != 2 or argv[0] not in ('check-tag', 'notes'):
        print(__doc__.strip(), file=sys.stderr)
        return 2
    command, tag = argv
    try:
        if command == 'check-tag':
            print(check_tag(tag))
        else:
            sys.stdout.write(notes(tag))
    except (OSError, ValueError) as error:
        print(f'error: {error}', file=sys.stderr)
        return 2
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
