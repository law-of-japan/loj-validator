import contextlib
import io
from pathlib import Path
import tempfile
import unittest

import release


class ReleaseTests(unittest.TestCase):
    def workspace(self, cargo):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        (root / 'Cargo.toml').write_text(cargo, encoding='utf-8')
        for snapshot, commit in (('loj-spec', 'a' * 40), ('loj-spec-v1alpha1', 'b' * 40)):
            (root / 'vendor' / snapshot).mkdir(parents=True)
            (root / 'vendor' / snapshot / 'COMMIT').write_text(commit + '\n', encoding='utf-8')
        for name, suite in (('one', 'loj/v1alpha3'), ('two', 'common/v1alpha1'), ('old', None)):
            manifest = root / 'vendor/loj-spec/conformance' / name / 'manifest.json'
            manifest.parent.mkdir(parents=True)
            manifest.write_text('{"cases": []}' if suite is None else f'{{"suite": "{suite}", "cases": []}}')
        return root

    def test_the_tag_must_name_the_workspace_version(self):
        root = self.workspace('[package]\nversion = "9.9.9"\n[workspace.package]\nversion = "0.2.0"\nedition = "2021"\n')
        self.assertEqual(release.check_tag('v0.2.0', root), '0.2.0')
        for tag in ('0.2.0', 'v0.2', 'v0.2.1', 'v9.9.9', 'v0.2.0-rc.1', 'refs/tags/v0.2.0'):
            with self.assertRaises(ValueError, msg=tag):
                release.check_tag(tag, root)

    def test_a_version_that_is_not_major_minor_patch_is_refused(self):
        for version in ('0.2', '0.2.0-rc.1', '01.2.0'):
            root = self.workspace(f'[workspace.package]\nversion = "{version}"\n')
            with self.assertRaises(ValueError, msg=version):
                release.check_tag(f'v{version}', root)
        with self.assertRaises(ValueError):
            release.workspace_version(self.workspace('[package]\nversion = "0.1.0"\n'))

    def test_notes_name_the_pinned_specifications_suites_and_assets(self):
        root = self.workspace('[workspace.package]\nversion = "0.2.0"\n')
        text = release.notes('v0.2.0', root)
        self.assertIn('`SPEC_COMMIT` = `' + 'a' * 40 + '`', text)
        self.assertIn('b' * 40, text)
        self.assertLess(text.index('`common/v1alpha1`'), text.index('`loj/v1alpha3`'))
        self.assertIn('/blob/v0.2.0/docs/output-contract.md', text)
        for target, _, suffix in release.TARGETS:
            self.assertIn(f'`loj-validator-0.2.0-{target}{suffix}`', text)
        with self.assertRaises(ValueError):
            release.notes('v0.1.0', root)

    def test_notes_put_the_changes_of_the_version_first(self):
        root = self.workspace('[workspace.package]\nversion = "0.2.0"\n')
        without = release.notes('v0.2.0', root)
        self.assertTrue(without.startswith('loj-validator 0.2.0\n\n## 固定している仕様\n'))
        folder = root / 'docs/release-notes'
        folder.mkdir(parents=True)
        # The file of another version changes nothing.
        (folder / 'v0.1.0.md').write_text('## 破壊的な変更\n', encoding='utf-8')
        self.assertEqual(release.notes('v0.2.0', root), without)
        text = '## 破壊的な変更\n\n- 架空の変更'
        (folder / 'v0.2.0.md').write_text(f'\n{text}\n\n', encoding='utf-8')
        head, tail = without.split('## 固定している仕様', 1)
        self.assertEqual(release.notes('v0.2.0', root), f'{head}{text}\n\n## 固定している仕様{tail}')

    def test_an_empty_file_of_changes_is_refused(self):
        root = self.workspace('[workspace.package]\nversion = "0.2.0"\n')
        (root / 'docs/release-notes').mkdir(parents=True)
        (root / 'docs/release-notes/v0.2.0.md').write_text('\n', encoding='utf-8')
        with self.assertRaises(ValueError):
            release.notes('v0.2.0', root)

    def test_a_malformed_commit_is_refused(self):
        root = self.workspace('[workspace.package]\nversion = "0.2.0"\n')
        (root / 'vendor/loj-spec/COMMIT').write_text('main\n', encoding='utf-8')
        with self.assertRaises(ValueError):
            release.notes('v0.2.0', root)

    def test_the_command_line_exits_2_on_a_mismatch(self):
        with contextlib.redirect_stderr(io.StringIO()), contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(release.main(['check-tag', 'v0.0.0-never']), 2)
            self.assertEqual(release.main(['publish', 'v0.1.0']), 2)
            self.assertEqual(release.main([]), 2)

    def test_the_repository_itself_has_a_releasable_version_and_notes(self):
        version = release.workspace_version()
        self.assertTrue(release.VERSION.fullmatch(version))
        text = release.notes(f'v{version}')
        suites = release.suites()
        self.assertTrue(suites)
        for suite in suites:
            self.assertIn(f'- `{suite}`', text)
        # Every file of changes is named by a release tag, or no release has it.
        for path in (release.ROOT / 'docs/release-notes').iterdir():
            self.assertRegex(path.name, rf'^v{release.VERSION.pattern}\.md$')


if __name__ == '__main__':
    unittest.main()
