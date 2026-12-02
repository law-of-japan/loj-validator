import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import validate_law


class ValidationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo = self.root / 'law'
        self.validator = self.root / 'validator'
        self.output = self.root / 'reports'
        self.repo.mkdir()
        (self.repo / 'history.yaml').write_text('synthetic fixture')
        binary = self.validator / 'target/release' / ('loj-validator.exe' if os.name == 'nt' else 'loj-validator')
        binary.parent.mkdir(parents=True)
        binary.write_bytes(b'synthetic executable')
        spec = self.validator / 'vendor/loj-spec/COMMIT'
        spec.parent.mkdir(parents=True)
        spec.write_text('b' * 40)

    def run_checks(self, codes, stdout=b'{"results": [{"check": "L0", "result": "pass"}]}', outputs=None):
        """Run L0, L1, L3 and rebuild with one exit code each, and the same report unless
        `outputs` gives one report per check in that order."""
        codes = iter(codes)
        reports = iter(outputs) if outputs is not None else None

        def execute(command, **kwargs):
            kwargs['stdout'].write(next(reports) if reports else stdout)
            kwargs['stderr'].write(b'diagnostic')
            return subprocess.CompletedProcess(command, next(codes))

        with patch.object(validate_law, 'git', return_value='a' * 40), patch.object(validate_law.subprocess, 'run', side_effect=execute) as run:
            status = validate_law.validate(self.repo, self.validator, self.output)
        return status, run

    def test_all_independent_checks_and_provenance(self):
        status, run = self.run_checks([0, 0, 0, 0])
        self.assertEqual(status, 0)
        self.assertEqual(run.call_count, 4)
        summary = json.loads((self.output / 'summary.json').read_text())
        self.assertEqual([item['check'] for item in summary], ['L0', 'L1', 'L3', 'rebuild'])
        provenance = json.loads((self.output / 'provenance.json').read_text())
        self.assertEqual(provenance['repositoryCommit'], 'a' * 40)
        self.assertEqual(provenance['specCommit'], 'b' * 40)
        self.assertEqual((self.output / 'L3.stderr.txt').read_bytes(), b'diagnostic')

    def summary(self):
        return json.loads((self.output / 'summary.json').read_text())

    def test_not_applicable_check_does_not_fail_the_run(self):
        passed = b'{"diagnostics": [], "results": [{"check": "L3", "result": "pass"}]}'
        empty = b'{"diagnostics": [], "results": [{"check": "rebuild", "result": "notApplicable"}]}'
        # Checks run as L0, L1, L3, rebuild. The cases are a repository without
        # rebuild.yaml, and one holding only absent-text revisions (no packages for
        # L0 and L1) and no rebuild.yaml either.
        for codes, outputs, expected in [
            ([0, 0, 0, 3], [passed] * 3 + [empty], ['pass', 'pass', 'pass', 'notApplicable']),
            ([3, 3, 0, 3], [empty, empty, passed, empty], ['notApplicable', 'notApplicable', 'pass', 'notApplicable']),
        ]:
            with self.subTest(codes=codes):
                status, _ = self.run_checks(codes, outputs=outputs)
                self.assertEqual(status, 0)
                summary = self.summary()
                self.assertEqual([item['outcome'] for item in summary], expected)
                self.assertEqual([item['exitCode'] for item in summary], codes)

    def test_real_incomplete_is_not_mistaken_for_not_applicable(self):
        passed = b'{"results": [{"check": "L3", "result": "pass"}]}'
        reports = [
            b'{"results": [{"check": "rebuild", "result": "incomplete"}]}',
            b'{"results": [{"check": "L0", "result": "notApplicable"}, {"check": "L0", "result": "incomplete"}]}',
            b'{"results": [{"check": "rebuild", "result": "notApplicable"}],'
            b' "diagnostics": [{"class": "error", "rule": "REB-01"}]}',
            b'{"results": [{"check": "rebuild", "result": "notApplicable"}],'
            b' "diagnostics": [{"class": "undetermined", "rule": "REB-01"}]}',
            b'{"results": [{"check": "rebuild", "result": "notApplicable"}],'
            b' "diagnostics": [{"class": "pending", "rule": "REB-01"}]}',
            b'{"results": [{"check": "rebuild", "result": "notApplicable"}],'
            b' "diagnostics": [{"class": "futureClass", "rule": "REB-01"}]}',
            b'{"results": [{"check": "rebuild", "result": "notApplicable"}], "diagnostics": {}}',
            b'{"results": [{"check": "rebuild", "result": "notApplicable"}],'
            b' "error": {"kind": "incomplete", "message": "limit"}}',
            b'{"error": {"kind": "incomplete", "message": "limit"}}',
        ]
        for report in reports:
            with self.subTest(report=report):
                status, _ = self.run_checks([0, 0, 0, 3], outputs=[passed] * 3 + [report])
                self.assertEqual(status, 1)
                self.assertEqual(self.summary()[-1]['outcome'], 'incomplete')

    def test_warnings_do_not_prevent_not_applicable(self):
        passed = b'{"results": [{"check": "L3", "result": "pass"}]}'
        empty = (b'{"results": [{"check": "rebuild", "result": "notApplicable"}],'
                 b' "diagnostics": [{"class": "warning", "rule": "TIME-03"}]}')
        self.assertEqual(self.run_checks([0, 0, 0, 3], outputs=[passed] * 3 + [empty])[0], 0)
        self.assertEqual(self.summary()[-1]['outcome'], 'notApplicable')

    def test_outcome_checks_exit_code_independently(self):
        for code, expected in [(0, 'pass'), (1, 'fail'), (2, 'error'), (3, 'notApplicable')]:
            with self.subTest(code=code):
                self.assertEqual(validate_law.outcome(code, valid_json=True, not_applicable=True), expected)

    def test_not_applicable_requires_incomplete_exit_code(self):
        passed = b'{"results": [{"check": "L3", "result": "pass"}]}'
        empty = b'{"results": [{"check": "rebuild", "result": "notApplicable"}]}'
        for code, expected in [(0, 'incomplete'), (1, 'fail'), (2, 'error')]:
            with self.subTest(code=code):
                status, _ = self.run_checks([0, 0, 0, code], outputs=[passed] * 3 + [empty])
                self.assertEqual(status, 1)
                self.assertEqual(self.summary()[-1]['outcome'], expected)

    def test_nothing_passed_is_not_a_pass(self):
        empty = b'{"results": [{"check": "L0", "result": "notApplicable"}]}'
        status, _ = self.run_checks([3] * 4, empty)
        self.assertEqual(status, 1)
        self.assertEqual({item['outcome'] for item in self.summary()}, {'notApplicable'})

    def test_timeout_remains_incomplete(self):
        with patch.object(validate_law, 'git', return_value='a' * 40), patch.object(
                validate_law.subprocess, 'run', side_effect=subprocess.TimeoutExpired('validator', 120)):
            self.assertEqual(validate_law.validate(self.repo, self.validator, self.output), 1)
        self.assertEqual({item['outcome'] for item in self.summary()}, {'incomplete'})

    def test_failure_error_and_incomplete_do_not_skip_other_checks(self):
        for code in (1, 2, 3):
            with self.subTest(code=code):
                status, run = self.run_checks([code, 0, 0, 0])
                self.assertEqual(status, 1)
                self.assertEqual(run.call_count, 4)

    def test_malformed_report_cannot_pass(self):
        for code in (0, 1, 2, 3):
            for stdout in (b'not JSON', b'[]', b'null', b'{}', b'{"results": []}', b'{"results": [{}]}'):
                with self.subTest(code=code, stdout=stdout):
                    status, _ = self.run_checks([code] * 4, stdout)
                    self.assertEqual(status, 1)

    def test_package_cannot_masquerade_as_repository(self):
        (self.repo / 'history.yaml').unlink()
        self.assertEqual(validate_law.validate(self.repo, self.validator, self.output), 2)
        self.assert_runner_error('configuration', 'history.yaml')

    def assert_runner_error(self, kind, message):
        summary = json.loads((self.output / 'summary.json').read_text())
        self.assertEqual(summary[-1]['error']['kind'], kind)
        self.assertIn(message, summary[-1]['error']['message'])

    def test_invalid_base_is_rejected_before_git_or_provenance(self):
        for base in ('main', '0' * 40):
            with self.subTest(base=base), patch.object(validate_law, 'git') as git:
                self.assertEqual(validate_law.validate(self.repo, self.validator, self.output, base), 2)
                git.assert_not_called()
        self.assertFalse((self.output / 'provenance.json').exists())
        self.assert_runner_error('configuration', 'full commit SHA')

    def test_invalid_legacy_boundary(self):
        # The mocked head is also invalid as a boundary.
        for boundary in ('main', '0' * 40, 'a' * 40):
            with self.subTest(boundary=boundary), patch.object(validate_law, 'git', return_value='a' * 40), patch.object(validate_law, 'git_run', return_value=subprocess.CompletedProcess(['git'], 0)):
                self.assertEqual(validate_law.validate(self.repo, self.validator, self.output,
                                                       'b' * 40, boundary), 2)
                self.assert_runner_error('configuration', 'legacy-boundary')

    def test_boundary_requires_change_base(self):
        self.assertEqual(validate_law.validate(self.repo, self.validator, self.output,
                                               legacy_boundary='b' * 40), 2)
        self.assert_runner_error('configuration', 'legacy-boundary requires change-base')

    def test_boundary_must_be_reachable_from_head(self):
        results = [subprocess.CompletedProcess(['git'], code) for code in (0, 1)]
        with patch.object(validate_law, 'git', return_value='a' * 40), patch.object(validate_law, 'git_run', side_effect=results):
            self.assertEqual(validate_law.validate(self.repo, self.validator, self.output,
                                                   'b' * 40, 'c' * 40), 2)
        self.assert_runner_error('configuration', 'legacy-boundary must be an ancestor')

    def test_zero_exit_cannot_override_negative_or_no_applicable_results(self):
        for state in ('fail', 'incomplete', 'notApplicable'):
            report = json.dumps({'results': [{'check': 'L0', 'result': state}]}).encode()
            with self.subTest(state=state):
                self.assertEqual(self.run_checks([0] * 4, report)[0], 1)
        for state in ('fail', 'incomplete'):
            self.assertFalse(validate_law.valid_report({'results': [
                {'check': 'L0', 'result': 'pass'}, {'check': 'L1', 'result': state},
            ]}, 0))
        self.assertTrue(validate_law.valid_report({'results': [
            {'check': 'L0', 'result': 'pass'}, {'check': 'L1', 'result': 'notApplicable'},
        ]}, 0))

    def test_equal_base_is_rejected_before_ancestry_check(self):
        with patch.object(validate_law, 'git', return_value='a' * 40), patch.object(validate_law, 'git_run') as run:
            self.assertEqual(validate_law.validate(self.repo, self.validator, self.output, 'a' * 40), 2)
            run.assert_not_called()
        self.assert_runner_error('configuration', 'precede')

    def test_nonancestor_and_git_failure_are_distinct(self):
        for code, expected, kind in [(1, 2, 'configuration'), (128, 3, 'incomplete')]:
            with self.subTest(code=code), patch.object(validate_law, 'git', return_value='a' * 40), patch.object(validate_law, 'git_run', return_value=subprocess.CompletedProcess(['git'], code)):
                self.assertEqual(validate_law.validate(self.repo, self.validator, self.output, 'b' * 40), expected)
            self.assert_runner_error(kind, 'ancestor' if code == 1 else '128')

    def test_existing_temporary_ref_is_preserved(self):
        with patch.object(validate_law, 'git', return_value='a' * 40) as git, patch.object(validate_law, 'git_run', return_value=subprocess.CompletedProcess(['git'], 0)):
            self.assertEqual(validate_law.validate(self.repo, self.validator, self.output, 'b' * 40), 2)
            self.assertFalse(any('update-ref' in call.args for call in git.call_args_list))
        self.assert_runner_error('configuration', 'already exists')

    def test_missing_binary_is_incomplete(self):
        for binary in (self.validator / 'target/release').iterdir():
            binary.unlink()
        with patch.object(validate_law, 'git', return_value='a' * 40):
            self.assertEqual(validate_law.validate(self.repo, self.validator, self.output), 3)
        self.assert_runner_error('incomplete', 'loj-validator')

    def test_spawn_failure_preserves_other_checks(self):
        for error in (FileNotFoundError('binary disappeared'), subprocess.TimeoutExpired('validator', 120)):
            with self.subTest(error=error), patch.object(validate_law, 'git', return_value='a' * 40), patch.object(validate_law.subprocess, 'run', side_effect=error) as run:
                self.assertEqual(validate_law.validate(self.repo, self.validator, self.output), 1)
                self.assertEqual(run.call_count, 4)
            summary = json.loads((self.output / 'summary.json').read_text())
            self.assertEqual(summary[0]['exitCode'], 3)
            self.assertEqual(summary[0]['error']['kind'], 'incomplete')

    def test_large_report_is_incomplete(self):
        with patch.object(validate_law, 'MAX_REPORT_BYTES', 1):
            self.assertEqual(self.run_checks([0] * 4)[0], 1)
        summary = json.loads((self.output / 'summary.json').read_text())
        self.assertEqual(summary[0]['exitCode'], 3)
        self.assertEqual(summary[0]['validatorExitCode'], 0)

    def test_cleanup_failure_does_not_hide_bundle_failure(self):
        def git(repo, *args):
            if args[0] == 'bundle':
                raise OSError('bundle failed')
            if args[:2] == ('update-ref', '-d'):
                raise OSError('cleanup failed')
            return 'a' * 40

        results = [subprocess.CompletedProcess(['git'], 0), subprocess.CompletedProcess(['git'], 1)]
        with patch.object(validate_law, 'git', side_effect=git), patch.object(validate_law, 'git_run', side_effect=results):
            self.assertEqual(validate_law.validate(self.repo, self.validator, self.output, 'b' * 40), 3)
        self.assert_runner_error('incomplete', 'bundle failed')

    def test_git_environment_is_isolated(self):
        with patch.dict(os.environ, {'GIT_DIR': 'untrusted', 'GIT_CONFIG_COUNT': '1'}), patch.object(validate_law.subprocess, 'run') as run:
            validate_law.git_run(self.repo, 'rev-parse', 'HEAD')
        env = run.call_args.kwargs['env']
        self.assertNotIn('GIT_DIR', env)
        self.assertNotIn('GIT_CONFIG_COUNT', env)
        self.assertEqual(env['GIT_CONFIG_NOSYSTEM'], '1')
        self.assertEqual(env['GIT_TERMINAL_PROMPT'], '0')
        self.assertEqual(env['GIT_CONFIG_GLOBAL'], os.devnull)
        self.assertIn(f'core.hooksPath={os.devnull}', run.call_args.args[0])

    def test_change_bundle_contains_detached_head_and_is_removed(self):
        subprocess.run(['git', 'init', str(self.repo)], check=True, capture_output=True)
        for key, value in [('user.name', 'Test'), ('user.email', 'test@example.invalid')]:
            validate_law.git(self.repo, 'config', key, value)
        validate_law.git(self.repo, 'add', '.')
        validate_law.git(self.repo, 'commit', '-m', 'old history')
        old = validate_law.git(self.repo, 'rev-parse', 'HEAD')
        validate_law.git(self.repo, 'commit', '--allow-empty', '-m', 'boundary')
        base = validate_law.git(self.repo, 'rev-parse', 'HEAD')
        validate_law.git(self.repo, 'checkout', '--detach')
        (self.repo / 'history.yaml').write_text('changed synthetic fixture')
        validate_law.git(self.repo, 'commit', '-am', 'head')
        head = validate_law.git(self.repo, 'rev-parse', 'HEAD')
        real_git, real_run = validate_law.git, subprocess.run
        calls = []
        bundles = []

        def git(repo, *args):
            return 'c' * 40 if repo == self.validator else real_git(repo, *args)

        def run(command, **kwargs):
            if command[0] == 'git':
                return real_run(command, **kwargs)
            calls.append(command)
            if '--base' in command:
                bundle = Path(command[2])
                bundles.append(bundle)
                self.assertNotEqual(bundle.parent, self.output)
                refs = real_git(self.repo, 'bundle', 'list-heads', str(bundle))
                self.assertIn(head + ' refs/heads/loj-ci-validation', refs)
                imported = self.root / 'imported'
                real_git(self.root, 'init', '--bare', str(imported))
                real_git(imported, 'fetch', str(bundle), 'refs/heads/loj-ci-validation')
                self.assertEqual(real_git(imported, 'rev-parse', 'FETCH_HEAD^'), base)
                self.assertEqual(real_git(imported, 'rev-parse', base + '^'), old)
                real_git(imported, 'cat-file', '-e', old + '^{commit}')
                self.assertEqual(command[command.index('--legacy-boundary') + 1], base)
                self.assertEqual(command[command.index('--base') + 1], base)
                self.assertEqual(command[command.index('--head') + 1], head)
            kwargs['stdout'].write(b'{"results": [{"check": "L0", "result": "pass"}]}')
            return subprocess.CompletedProcess(command, 0)

        with patch.object(validate_law, 'git', side_effect=git), patch.object(validate_law.subprocess, 'run', side_effect=run):
            self.assertEqual(validate_law.validate(self.repo, self.validator, self.output, base, base), 0)
        provenance = json.loads((self.output / 'provenance.json').read_text())
        self.assertEqual(provenance['legacyBoundary'], base)
        self.assertTrue(all('--legacy-boundary' not in command for command in calls[:-1]))
        self.assertEqual(len(calls), 5)
        self.assertEqual(len(bundles), 1)
        self.assertFalse(bundles[0].exists())
        self.assertNotIn('loj-ci-validation', real_git(self.repo, 'show-ref'))



class RegistryValidationTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.repo = self.root / 'registry'
        self.validator = self.root / 'validator'
        self.output = self.root / 'reports'
        (self.repo / 'records').mkdir(parents=True)
        binary = self.validator / 'target/release' / ('loj-validator.exe' if os.name == 'nt' else 'loj-validator')
        binary.parent.mkdir(parents=True)
        binary.write_bytes(b'synthetic executable')
        spec = self.validator / 'vendor/loj-spec/COMMIT'
        spec.parent.mkdir(parents=True)
        spec.write_text('b' * 40)

    def summary(self):
        return json.loads((self.output / 'summary.json').read_text())

    def validate(self, *args, **kwargs):
        kwargs.setdefault('repository_kind', 'registry')
        kwargs.setdefault('registration_space', 'law-of-japan')
        return validate_law.validate(self.repo, self.validator, self.output, *args, **kwargs)

    @staticmethod
    def ancestor_then_no_ref():
        # The base is an ancestor of head, and the temporary bundle ref is absent.
        return [subprocess.CompletedProcess(['git'], 0), subprocess.CompletedProcess(['git'], 1)]

    def run_checks(self, codes, base=''):
        codes = iter(codes)
        commands = []

        def execute(command, **kwargs):
            commands.append(command)
            kwargs['stdout'].write(b'{"results": [{"check": "registry", "result": "pass"}]}')
            return subprocess.CompletedProcess(command, next(codes))

        with patch.object(validate_law, 'git', return_value='a' * 40), patch.object(
                validate_law, 'git_run', side_effect=self.ancestor_then_no_ref()), patch.object(
                validate_law.subprocess, 'run', side_effect=execute):
            status = self.validate(base)
        return status, commands

    def test_registry_runs_only_the_registry_check(self):
        status, commands = self.run_checks([0])
        self.assertEqual(status, 0)
        self.assertEqual(len(commands), 1)
        self.assertEqual(commands[0][1:], ['check', str(self.repo.resolve()), '--check', 'registry',
                                           '--registration-space', 'law-of-japan', '--format', 'json'])
        self.assertEqual([item['check'] for item in self.summary()], ['registry'])
        provenance = json.loads((self.output / 'provenance.json').read_text())
        self.assertEqual(provenance['repositoryKind'], 'registry')
        self.assertEqual(provenance['registrationSpace'], 'law-of-japan')

    def test_registry_failure_fails_the_run(self):
        for code, expected in [(1, 'fail'), (2, 'error'), (3, 'incomplete')]:
            with self.subTest(code=code):
                self.assertEqual(self.run_checks([code])[0], 1)
                self.assertEqual(self.summary()[-1]['outcome'], expected)

    def test_registry_change_check_declares_the_repository_kind(self):
        status, commands = self.run_checks([0, 0], base='b' * 40)
        self.assertEqual(status, 0)
        change = commands[-1]
        self.assertEqual(change[change.index('--repository-kind') + 1], 'registry')
        self.assertEqual(change[change.index('--base') + 1], 'b' * 40)
        self.assertNotIn('--legacy-boundary', change)
        self.assertEqual([item['check'] for item in self.summary()], ['registry', 'change'])

    def test_law_change_check_declares_the_law_kind(self):
        (self.repo / 'history.yaml').write_text('synthetic fixture')
        commands = []

        def execute(command, **kwargs):
            commands.append(command)
            kwargs['stdout'].write(b'{"results": [{"check": "L0", "result": "pass"}]}')
            return subprocess.CompletedProcess(command, 0)

        with patch.object(validate_law, 'git', return_value='a' * 40), patch.object(
                validate_law, 'git_run', side_effect=self.ancestor_then_no_ref()), patch.object(
                validate_law.subprocess, 'run', side_effect=execute):
            self.assertEqual(validate_law.validate(self.repo, self.validator, self.output, 'b' * 40), 0)
        self.assertEqual(commands[-1][commands[-1].index('--repository-kind') + 1], 'law')

    def test_configuration_errors_are_rejected_before_git(self):
        cases = [
            ({'registration_space': ''}, 'registration-space'),
            ({'registration_space': 'Law_of_Japan'}, 'registration-space'),
            ({'registration_space': 'law-of-japan\n'}, 'registration-space'),
            ({'legacy_boundary': 'c' * 40}, 'only to a law repository'),
            ({'repository_kind': 'law'}, 'only to a registry'),
            ({'repository_kind': 'spec'}, 'repository-kind'),
        ]
        for kwargs, message in cases:
            with self.subTest(kwargs=kwargs), patch.object(validate_law, 'git') as git:
                self.assertEqual(self.validate('b' * 40, **kwargs), 2)
                git.assert_not_called()
                self.assertEqual(self.summary()[-1]['error']['kind'], 'configuration')
                self.assertIn(message, self.summary()[-1]['error']['message'])
        self.assertFalse((self.output / 'provenance.json').exists())

    def test_registry_requires_records_directory(self):
        (self.repo / 'records').rmdir()
        self.assertEqual(self.validate(), 2)
        self.assertIn('records', self.summary()[-1]['error']['message'])


if __name__ == '__main__':
    unittest.main()
