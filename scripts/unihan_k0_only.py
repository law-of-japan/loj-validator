#!/usr/bin/env python3
"""Print the CJK compatibility ideographs whose IRG sources are all K0 (GLYPH-06).

loj-glyphs/v1alpha2 GLYPH-06 defines a K0-only compatibility ideograph from
the Unicode 15.1 Unihan data that VAL-08 pins: every kIRG_*Source value of the
character itself starts with "K0-", and there is at least one. The validator
embeds the result as a table; this script regenerates it.

Usage: python -I scripts/unihan_k0_only.py Unihan.zip

The archive is https://www.unicode.org/Public/15.1.0/ucd/Unihan.zip. The table
in crates/law-semantic/src/repository/k0_only.rs was generated from an archive
with SHA-256 a0226610e324bcf784ac380e11f4cbf533ee1e6b3d028b0991bf8c0dc3f85853
whose Unihan_IRGSources.txt declares "Unicode version: 15.1.0".
"""

import sys
import zipfile


def compatibility(code):
    """CJK compatibility ideographs with a canonical decomposition (GLYPH-11).

    Keep in sync with compat() in crates/law-semantic/src/repository/glyphs.rs;
    the tests of k0_only.rs check every generated code point against it.
    """
    unified = {0xFA0E, 0xFA0F, 0xFA11, 0xFA13, 0xFA14, 0xFA1F,
               0xFA21, 0xFA23, 0xFA24, 0xFA27, 0xFA28, 0xFA29}
    return (0xF900 <= code <= 0xFA6D or 0xFA70 <= code <= 0xFAD9
            or 0x2F800 <= code <= 0x2FA1D) and code not in unified


def main(path):
    with zipfile.ZipFile(path) as archive:
        text = archive.read('Unihan_IRGSources.txt').decode('utf-8')
    if '# Unicode version: 15.1.0' not in text.splitlines()[:5]:
        raise SystemExit('not the Unicode 15.1.0 Unihan data')
    sources = {}
    for line in text.splitlines():
        if not line or line.startswith('#'):
            continue
        columns = line.split('\t')
        if len(columns) != 3:
            raise SystemExit(f'unexpected line in Unihan_IRGSources.txt: {line!r}')
        code, field, value = columns
        if field.startswith('kIRG_') and field.endswith('Source'):
            sources.setdefault(int(code[2:], 16), []).append((field, value))
    found = sorted(
        code for code, values in sources.items()
        if compatibility(code)
        and all(field == 'kIRG_KSource' and value.startswith('K0-') for field, value in values)
    )
    for code in found:
        print(f'0x{code:04X}')
    print(f'{len(found)} code points', file=sys.stderr)


if __name__ == '__main__':
    main(sys.argv[1])
