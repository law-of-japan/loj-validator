"""Run independent law-repository or registry checks without executing code from the checked repo."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

CHECK_TIMEOUT_SECONDS = 120
MAX_REPORT_BYTES = 16 * 1024 * 1024
NOT_APPLICABLE_DIAGNOSTIC_CLASSES = ('warning',)
REPOSITORY_KINDS = ('law', 'registry')
REGISTRATION_SPACE = re.compile('[a-z][a-z0-9-]*')


def valid_report(report, exit_code):
    if not isinstance(report, dict):
        return False
    if exit_code != 0 and isinstance(report.get('error'), dict):
        return True
    results = report.get('results')
    if exit_code == 0 and isinstance(results, list):
        if not any(isinstance(item, dict) and item.get('result') == 'pass' for item in results):
            return False
        if any(not isinstance(item, dict) or item.get('result') not in ('pass', 'notApplicable') for item in results):
            return False
    return isinstance(results, list) and bool(results) and all(
        isinstance(item, dict)
        and isinstance(item.get('check'), str) and bool(item['check'])
        and item.get('result') in ('pass', 'fail', 'incomplete', 'notApplicable')
        for item in results
    )


def not_applicable_only(report, exit_code):
    """True when a report shows that nothing applied, as opposed to an incomplete check.

    The validator exits with 3 both when nothing applied and when a check is incomplete,
    so only the report content can tell them apart. Diagnostics are allow-listed: the
    validator's classes are error, warning, undetermined and pending, and only warning
    leaves nothing undecided. Any other or future class keeps the check incomplete.
    Callers must first accept the report with valid_report().
    """
    if exit_code != 3 or not isinstance(report, dict) or 'error' in report:
        return False
    results = report.get('results')
    diagnostics = report.get('diagnostics', [])
    return (
        isinstance(results, list) and bool(results)
        and all(isinstance(item, dict) and item.get('result') == 'notApplicable' for item in results)
        and isinstance(diagnostics, list)
        and all(isinstance(item, dict) and item.get('class') in NOT_APPLICABLE_DIAGNOSTIC_CLASSES
                for item in diagnostics)
    )


def outcome(exit_code, *, valid_json, not_applicable):
    if not valid_json:
        return 'incomplete'
    if not_applicable and exit_code == 3:
        return 'notApplicable'
    return {0: 'pass', 1: 'fail', 2: 'error'}.get(exit_code, 'incomplete')


def git_run(repository, *args, check=True):
    env = {key: value for key, value in os.environ.items() if not key.upper().startswith('GIT_')}
    env.update(GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL=os.devnull, GIT_TERMINAL_PROMPT='0')
    return subprocess.run(
        ['git', '-c', f'core.hooksPath={os.devnull}', '-c', 'gc.auto=0',
         '-C', str(repository), *args],
        text=True, capture_output=True, check=check, env=env, timeout=120,
    )


def git(repository, *args):
    return git_run(repository, *args).stdout.strip()


def executable_path(validator):
    """Where the release build of the CLI is, whether built here or fetched by fetch_release.py."""
    return Path(validator) / 'target/release' / ('loj-validator.exe' if os.name == 'nt' else 'loj-validator')


def write_json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')


def validate(repository, validator, output, change_base='', legacy_boundary='',
             repository_kind='law', registration_space=''):
    output = Path(output).resolve()
    summary = []
    try:
        output.mkdir(parents=True, exist_ok=True)
        if repository_kind not in REPOSITORY_KINDS:
            raise ValueError(f'repository-kind must be one of {", ".join(REPOSITORY_KINDS)}')
        if repository_kind == 'registry':
            if not REGISTRATION_SPACE.fullmatch(registration_space):
                raise ValueError('A registry requires registration-space matching [a-z][a-z0-9-]*')
            if legacy_boundary:
                # The validator rejects a legacy boundary for a registry (CHG-03).
                raise ValueError('legacy-boundary applies only to a law repository')
        elif registration_space:
            raise ValueError('registration-space applies only to a registry')
        commits = (('change-base', change_base), ('legacy-boundary', legacy_boundary))
        for name, commit in commits:
            if commit and (not re.fullmatch('[0-9a-f]{40}', commit) or commit == '0' * 40):
                raise ValueError(f'{name} must be a full commit SHA other than the zero SHA')
        if legacy_boundary and not change_base:
            raise ValueError('legacy-boundary requires change-base')
        # Keep Git history outside the artifact directory even on interruption.
        with tempfile.TemporaryDirectory(prefix='loj-ci-') as scratch:
            status = _validate(repository, validator, output, change_base, legacy_boundary,
                               repository_kind, registration_space, Path(scratch), summary)
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        status = 2 if isinstance(error, ValueError) else 3
        kind = 'configuration' if status == 2 else 'incomplete'
        message = str(error)
        print(f'{kind}: {message}', file=sys.stderr)
        summary.append({'check': 'runner', 'exitCode': status, 'outcome': 'error' if status == 2 else 'incomplete',
                        'error': {'kind': kind, 'message': message}})
    try:
        write_json(output / 'summary.json', summary)
    except OSError as error:
        print(f'incomplete: cannot write summary: {error}', file=sys.stderr)
        return 3
    return status


def _validate(repository, validator, output, change_base, legacy_boundary,
              repository_kind, registration_space, scratch, summary):
    repository, validator, output = (Path(p).resolve() for p in (repository, validator, output))
    output.mkdir(parents=True, exist_ok=True)
    if repository_kind == 'law' and not (repository / 'history.yaml').is_file():
        raise ValueError('A law repository with history.yaml is required')
    if repository_kind == 'registry' and not (repository / 'records').is_dir():
        raise ValueError('A registry with a records directory is required')
    head = git(repository, 'rev-parse', 'HEAD')
    for name, commit in (('change-base', change_base), ('legacy-boundary', legacy_boundary)):
        if not commit:
            continue
        if commit == head:
            raise ValueError(f'{name} must precede the checked head')
        ancestor = git_run(repository, 'merge-base', '--is-ancestor', commit, head, check=False)
        if ancestor.returncode == 1:
            raise ValueError(f'{name} must be an ancestor of the checked head')
        ancestor.check_returncode()
    executable = executable_path(validator)
    provenance = {
        'repositoryCommit': head,
        'validatorCommit': git(validator, 'rev-parse', 'HEAD'),
        'specCommit': (validator / 'vendor/loj-spec/COMMIT').read_text().strip(),
        'binarySha256': hashlib.sha256(executable.read_bytes()).hexdigest(),
        'repositoryKind': repository_kind,
        'note': ('Directory reports are not canonical-commit certification. '
                 + ('L2 and L4 are not checked.' if repository_kind == 'law'
                    else 'Records are not resolved against law repositories.')),
    }
    if legacy_boundary:
        provenance['legacyBoundary'] = legacy_boundary
    if registration_space:
        provenance['registrationSpace'] = registration_space
    write_json(output / 'provenance.json', provenance)
    if repository_kind == 'law':
        jobs = [(level, [str(repository), '--level', level]) for level in ('L0', 'L1', 'L3')]
        jobs.append(('rebuild', [str(repository), '--check', 'rebuild']))
    else:
        jobs = [('registry', [str(repository), '--check', 'registry',
                              '--registration-space', registration_space])]
    if change_base:
        # Never compare the synthetic PR merge commit. Export only the checked head
        # and its ancestors under a branch ref, as required by the bundle reader.
        bundle = scratch / 'change.bundle'
        ref = 'refs/heads/loj-ci-validation'
        previous = git_run(repository, 'show-ref', '--verify', '--quiet', ref, check=False)
        if previous.returncode == 0:
            raise ValueError('Temporary validation ref already exists')
        if previous.returncode != 1:
            previous.check_returncode()
        git(repository, 'update-ref', ref, head, '0' * 40)
        try:
            git(repository, 'bundle', 'create', str(bundle), ref)
        finally:
            original_error = sys.exc_info()[1]
            try:
                git(repository, 'update-ref', '-d', ref, head)
            except (OSError, subprocess.SubprocessError) as error:
                if original_error is None:
                    raise
                print(f'incomplete: temporary ref cleanup also failed: {error}', file=sys.stderr)
        args = [str(bundle), '--repository-kind', repository_kind, '--base', change_base, '--head', head]
        if legacy_boundary:
            args.extend(['--legacy-boundary', legacy_boundary])
        jobs.append(('change', args))
    for name, args in jobs:
        command = [str(executable), 'check', *args, '--format', 'json']
        report_path = output / f'{name}.json'
        try:
            # Stream to disk; only bounded reports are subsequently parsed in memory.
            with report_path.open('wb') as stdout, (output / f'{name}.stderr.txt').open('wb') as stderr:
                result = subprocess.run(command, stdout=stdout, stderr=stderr, timeout=CHECK_TIMEOUT_SECONDS)
        except (OSError, subprocess.TimeoutExpired) as error:
            message = str(error)
            write_json(output / f'{name}.json', {'error': {'kind': 'incomplete', 'message': message}})
            summary.append({'check': name, 'command': command, 'exitCode': 3, 'outcome': 'incomplete',
                            'error': {'kind': 'incomplete', 'message': message}})
            print(f'{name}: incomplete: {message}', file=sys.stderr)
            continue
        # A malformed or empty report is an execution failure, never a pass.
        try:
            if report_path.stat().st_size > MAX_REPORT_BYTES:
                summary.append({'check': name, 'command': command, 'exitCode': 3, 'outcome': 'incomplete',
                                'validatorExitCode': result.returncode,
                                'error': {'kind': 'incomplete', 'message': 'Report exceeds 16 MiB parsing limit'}})
                print(f'{name}: incomplete: report exceeds parsing limit', file=sys.stderr)
                continue
            report = json.loads(report_path.read_bytes())
            valid_json = valid_report(report, result.returncode)
            not_applicable = valid_json and not_applicable_only(report, result.returncode)
        except (ValueError, UnicodeError):
            valid_json = not_applicable = False
        state = outcome(result.returncode, valid_json=valid_json, not_applicable=not_applicable)
        summary.append({'check': name, 'command': command, 'exitCode': result.returncode,
                        'validJson': valid_json, 'outcome': state})
        print(f'{name}: exit {result.returncode}, JSON={valid_json}, outcome={state}', flush=True)
    # Nothing applicable is not a failure, but a run where nothing passed is not a pass.
    outcomes = [item['outcome'] for item in summary]
    passed = all(state in ('pass', 'notApplicable') for state in outcomes) and 'pass' in outcomes
    return 0 if passed else 1


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--repository', required=True)
    parser.add_argument('--validator', required=True)
    parser.add_argument('--output', required=True)
    parser.add_argument('--change-base', default='')
    parser.add_argument('--legacy-boundary', default='')
    # Not argparse choices: a bad value must still leave a configuration summary.json.
    parser.add_argument('--repository-kind', default='law')
    parser.add_argument('--registration-space', default='')
    args = parser.parse_args()
    raise SystemExit(validate(args.repository, args.validator, args.output, args.change_base, args.legacy_boundary,
                              args.repository_kind, args.registration_space))
