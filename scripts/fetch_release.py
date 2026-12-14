#!/usr/bin/env python3
"""Fetch a released loj-validator binary in place of building it (Python 3.9+, standard library only).

  fetch_release.py --validator DIR --version VERSION --sha256 HASH --output DIR

DIR is a checkout of law-of-japan/loj-validator at the commit the caller pinned
(validator-ref of the reusable workflows). The binary of release v<VERSION> is
used only when all of these hold:

- the checkout's workspace version is VERSION;
- the tag v<VERSION> in law-of-japan/loj-validator points at the checked-out
  commit, so the scripts run from the checkout belong to the same release;
- the SHA-256 of the downloaded file is HASH, the value the caller pinned. The
  SHA256SUMS file attached to the release is not trusted on its own: a replaced
  release would replace it too;
- the binary reports `loj-validator VERSION`.

The binary is then written where validate_law.py expects a release build.
Exit codes follow the validator: 0 fetched, 2 the pinned values do not agree
(configuration), 3 the release could not be fetched or run (incomplete). A
failure also leaves summary.json in the output directory, in the format of
validate_law.py, so it is never mistaken for a finding about the checked data.
"""

import argparse
import hashlib
import http.client
import os
from pathlib import Path
import platform
import re
import subprocess
import sys
import urllib.error
import urllib.request

import release
import validate_law

REPOSITORY_URL = f'https://github.com/{release.REPOSITORY}'
# The only release target the reusable workflows run on (ubuntu-latest).
TARGET = 'x86_64-unknown-linux-musl'
SHA256 = re.compile('[0-9a-f]{64}')
MAX_BINARY_BYTES = 64 * 1024 * 1024
DOWNLOAD_TIMEOUT_SECONDS = 60
CHUNK_BYTES = 1024 * 1024


class Incomplete(Exception):
    """The release could not be fetched or run: neither a pass nor a fail."""


def check_platform(system=None, machine=None):
    system = platform.system() if system is None else system
    machine = platform.machine() if machine is None else machine
    if system != 'Linux' or machine.lower() not in ('x86_64', 'amd64'):
        raise ValueError(f'a released binary is available here only for Linux x86_64, not {system} {machine}')


def check_pins(version, sha256):
    if not release.VERSION.fullmatch(version):
        raise ValueError('validator-version must be MAJOR.MINOR.PATCH without a leading v')
    if not SHA256.fullmatch(sha256):
        raise ValueError('validator-sha256 must be 64 lowercase hexadecimal digits')


def tag_commit(validator, tag):
    """The commit the remote tag points at, peeled when the tag is annotated."""
    ref = f'refs/tags/{tag}'
    try:
        listing = validate_law.git(validator, 'ls-remote', '--tags', REPOSITORY_URL, ref, f'{ref}^{{}}')
    except (OSError, subprocess.SubprocessError) as error:
        raise Incomplete(f'cannot list the tags of {REPOSITORY_URL}: {error}') from error
    refs = {}
    for line in listing.splitlines():
        commit, _, name = line.partition('\t')
        refs[name] = commit
    commit = refs.get(f'{ref}^{{}}', refs.get(ref))
    if commit is None:
        raise ValueError(f'{REPOSITORY_URL} has no tag {tag}')
    return commit


def download(url, opener=urllib.request.urlopen):
    """Return the bytes at URL, at most MAX_BINARY_BYTES of them."""
    try:
        with opener(url, timeout=DOWNLOAD_TIMEOUT_SECONDS) as response:
            data = bytearray()
            while True:
                chunk = response.read(CHUNK_BYTES)
                if not chunk:
                    return bytes(data)
                data.extend(chunk)
                if len(data) > MAX_BINARY_BYTES:
                    raise Incomplete(f'{url} exceeds {MAX_BINARY_BYTES} bytes')
    except (OSError, urllib.error.URLError, http.client.HTTPException) as error:
        raise Incomplete(f'cannot download {url}: {error}') from error


def install(data, executable):
    """Write the binary atomically and make it executable."""
    executable.parent.mkdir(parents=True, exist_ok=True)
    partial = executable.with_name(executable.name + '.partial')
    partial.write_bytes(data)
    partial.chmod(0o755)
    os.replace(partial, executable)


def reported_version(executable):
    try:
        result = subprocess.run([str(executable), '--version'], capture_output=True, text=True, timeout=30)
    except (OSError, subprocess.SubprocessError, UnicodeError) as error:
        raise Incomplete(f'cannot run the released binary: {error}') from error
    if result.returncode != 0:
        raise Incomplete(f'the released binary exited with {result.returncode} on --version')
    return result.stdout.strip()


def fetch(validator, version, sha256, *, opener=urllib.request.urlopen):
    """Fetch and install the binary of release v<version>; raise ValueError or Incomplete."""
    validator = Path(validator).resolve()
    check_pins(version, sha256)
    check_platform()
    workspace = release.workspace_version(validator)
    if workspace != version:
        raise ValueError(f'validator-ref is at version {workspace}, not validator-version {version}')
    tag = f'v{version}'
    try:
        head = validate_law.git(validator, 'rev-parse', 'HEAD')
    except (OSError, subprocess.SubprocessError) as error:
        raise Incomplete(f'cannot read the validator commit: {error}') from error
    tagged = tag_commit(validator, tag)
    if tagged != head:
        raise ValueError(f'tag {tag} points at {tagged}, not at validator-ref {head}')
    asset = release.asset_name(version, TARGET, '')
    data = download(f'{REPOSITORY_URL}/releases/download/{tag}/{asset}', opener)
    actual = hashlib.sha256(data).hexdigest()
    if actual != sha256:
        raise ValueError(f'{asset} has SHA-256 {actual}, not the pinned validator-sha256 {sha256}')
    executable = validate_law.executable_path(validator)
    install(data, executable)
    try:
        reported = reported_version(executable)
        if reported != f'loj-validator {version}':
            raise ValueError(f'the released binary reports {reported!r}, not loj-validator {version}')
    except BaseException:
        # Leave no unverified binary where validate_law.py would run it.
        executable.unlink(missing_ok=True)
        raise
    return executable


def run(validator, version, sha256, output, *, opener=urllib.request.urlopen):
    """Fetch the binary; on failure, also record the reason in OUTPUT/summary.json."""
    try:
        executable = fetch(validator, version, sha256, opener=opener)
    except (ValueError, Incomplete, OSError) as error:
        status = 2 if isinstance(error, ValueError) else 3
        kind = 'configuration' if status == 2 else 'incomplete'
        message = str(error)
        print(f'{kind}: {message}', file=sys.stderr)
        summary = [{'check': 'fetch-validator', 'exitCode': status,
                    'outcome': 'error' if status == 2 else 'incomplete',
                    'error': {'kind': kind, 'message': message}}]
        try:
            output = Path(output)
            output.mkdir(parents=True, exist_ok=True)
            validate_law.write_json(output / 'summary.json', summary)
        except OSError as write_error:
            print(f'incomplete: cannot write summary: {write_error}', file=sys.stderr)
            return 3
        return status
    print(f'fetched loj-validator {version} ({sha256}) to {executable}', flush=True)
    return 0


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--validator', required=True)
    parser.add_argument('--version', required=True)
    parser.add_argument('--sha256', required=True)
    parser.add_argument('--output', required=True)
    args = parser.parse_args()
    raise SystemExit(run(args.validator, args.version, args.sha256, args.output))
