import hashlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import urllib.error

import fetch_release
import validate_law

VERSION = '0.2.0'
HEAD = 'a' * 40
BINARY = b'synthetic released binary'
DIGEST = hashlib.sha256(BINARY).hexdigest()


class Response(io.BytesIO):
    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()


class FetchReleaseTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.validator = self.root / 'validator'
        self.output = self.root / 'reports'
        self.validator.mkdir()
        (self.validator / 'Cargo.toml').write_text(
            f'[workspace.package]\nversion = "{VERSION}"\n', encoding='utf-8')
        self.urls = []
        self.tags = f'{"c" * 40}\trefs/tags/v{VERSION}\n{HEAD}\trefs/tags/v{VERSION}^{{}}\n'
        self.reported = f'loj-validator {VERSION}\n'
        # The tests run on every CI platform; the platform check has its own test.
        patcher = patch.object(fetch_release, 'check_platform', lambda: None)
        patcher.start()
        self.addCleanup(patcher.stop)

    def git(self, repository, *args):
        if args[0] == 'rev-parse':
            return HEAD
        if args[0] == 'ls-remote':
            self.assertEqual(args[2], 'https://github.com/law-of-japan/loj-validator')
            return self.tags.strip()
        raise AssertionError(args)

    def opener(self, url, timeout):
        self.urls.append(url)
        return Response(BINARY)

    def run_fetch(self, version=VERSION, sha256=DIGEST, opener=None):
        def version_run(command, **kwargs):
            self.assertEqual(command[1:], ['--version'])
            if isinstance(self.reported, Exception):
                raise self.reported
            return subprocess.CompletedProcess(command, 0, stdout=self.reported, stderr='')

        with patch.object(validate_law, 'git', side_effect=self.git), \
                patch.object(fetch_release.subprocess, 'run', side_effect=version_run):
            return fetch_release.run(self.validator, version, sha256, self.output, opener=opener or self.opener)

    def summary(self):
        return json.loads((self.output / 'summary.json').read_text(encoding='utf-8'))

    def assert_rejected(self, status, kind, text):
        self.assertEqual(status, 2 if kind == 'configuration' else 3)
        [entry] = self.summary()
        self.assertEqual(entry['check'], 'fetch-validator')
        self.assertEqual(entry['error']['kind'], kind)
        self.assertIn(text, entry['error']['message'])
        self.assertEqual(entry['outcome'], 'error' if kind == 'configuration' else 'incomplete')

    def test_pinned_release_is_installed_where_validate_law_runs_it(self):
        self.assertEqual(self.run_fetch(), 0)
        self.assertEqual(self.urls, [
            f'https://github.com/law-of-japan/loj-validator/releases/download/v{VERSION}/'
            f'loj-validator-{VERSION}-x86_64-unknown-linux-musl'])
        self.assertEqual(validate_law.executable_path(self.validator).read_bytes(), BINARY)
        self.assertFalse((self.output / 'summary.json').exists())

    def test_lightweight_tag_is_compared_directly(self):
        self.tags = f'{HEAD}\trefs/tags/v{VERSION}\n'
        self.assertEqual(self.run_fetch(), 0)

    def test_hash_mismatch_is_rejected_and_nothing_is_installed(self):
        status = self.run_fetch(sha256='0' * 64)
        self.assert_rejected(status, 'configuration', f'not the pinned validator-sha256 {"0" * 64}')
        self.assertFalse(validate_law.executable_path(self.validator).exists())

    def test_tag_on_another_commit_is_rejected_before_downloading(self):
        for tags in (f'{"d" * 40}\trefs/tags/v{VERSION}\n',
                     f'{HEAD}\trefs/tags/v{VERSION}\n{"d" * 40}\trefs/tags/v{VERSION}^{{}}\n'):
            with self.subTest(tags=tags):
                self.tags = tags
                status = self.run_fetch()
                self.assert_rejected(status, 'configuration', f'not at validator-ref {HEAD}')
                self.assertEqual(self.urls, [])

    def test_missing_tag_is_a_configuration_error(self):
        self.tags = ''
        self.assert_rejected(self.run_fetch(), 'configuration', f'has no tag v{VERSION}')

    def test_version_other_than_the_checkout_is_rejected(self):
        status = self.run_fetch(version='0.2.1')
        self.assert_rejected(status, 'configuration', f'at version {VERSION}, not validator-version 0.2.1')

    def test_malformed_pins_are_rejected(self):
        for version, sha256, text in (
            (f'v{VERSION}', DIGEST, 'validator-version'),
            ('0.2', DIGEST, 'validator-version'),
            (VERSION, DIGEST.upper(), 'validator-sha256'),
            (VERSION, DIGEST[:-1], 'validator-sha256'),
            (VERSION, '', 'validator-sha256'),
        ):
            with self.subTest(version=version, sha256=sha256):
                self.assert_rejected(self.run_fetch(version, sha256), 'configuration', text)

    def test_binary_reporting_another_version_is_rejected(self):
        self.reported = 'loj-validator 0.1.0\n'
        self.assert_rejected(self.run_fetch(), 'configuration', "reports 'loj-validator 0.1.0'")
        self.assertFalse(validate_law.executable_path(self.validator).exists())

    def test_undecodable_version_output_is_incomplete(self):
        self.reported = UnicodeDecodeError('utf-8', b'\xff', 0, 1, 'synthetic invalid start byte')
        self.assert_rejected(self.run_fetch(), 'incomplete', 'cannot run the released binary')
        self.assertFalse(validate_law.executable_path(self.validator).exists())

    def test_download_failures_are_incomplete(self):
        def unreachable(url, timeout):
            raise urllib.error.URLError('synthetic network failure')

        def oversized(url, timeout):
            return Response(b'x' * (fetch_release.MAX_BINARY_BYTES + 1))

        for opener, text in ((unreachable, 'synthetic network failure'), (oversized, 'exceeds')):
            with self.subTest(text=text):
                self.assert_rejected(self.run_fetch(opener=opener), 'incomplete', text)
                self.assertFalse(validate_law.executable_path(self.validator).exists())

    def test_git_failure_is_incomplete(self):
        def failing(repository, *args):
            raise subprocess.CalledProcessError(128, ['git', *args])

        with patch.object(validate_law, 'git', side_effect=failing):
            status = fetch_release.run(self.validator, VERSION, DIGEST, self.output, opener=self.opener)
        self.assertEqual(status, 3)
        self.assertEqual(self.summary()[0]['error']['kind'], 'incomplete')


class PlatformTests(unittest.TestCase):
    def test_only_linux_x86_64_has_a_released_binary_here(self):
        fetch_release.check_platform('Linux', 'x86_64')
        for system, machine in (('Linux', 'aarch64'), ('Darwin', 'arm64'), ('Windows', 'AMD64')):
            with self.subTest(system=system, machine=machine), self.assertRaises(ValueError):
                fetch_release.check_platform(system, machine)


if __name__ == '__main__':
    unittest.main()
