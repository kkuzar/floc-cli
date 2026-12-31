"""end-to-end checks against hand-labelled physical lines."""
import json
import random
import re
import subprocess
import tempfile
from pathlib import Path

exe = Path(__file__).resolve().parents[1] / 'bin/floc'
cases = {
    'empty.go': (b'', ''),
    'c.c': (b'/*\n\n*/\n', 'MBM'),
    'url.go': (b's := "http://host" // note\n', 'C'),
    'nest.rs': (b'/* outer /* inner */ tail */\nx', 'MC'),
    'doc.py': (b'"""doc\n# string"""', 'CC'),
    'end.go': (b'\t\r\n// end', 'BM'),
    'script': (b'#!/usr/bin/env python3\npass', 'MC'),
    'with\nspace.py': (b'\xef\xbb\xbf# hi\n\v\f\n\xff', 'MBC'),
    'quote.c': (b'char *s = "\\"/*";\n/**/ x;\n', 'CC'),
    'long.go': (b'x' * (16 << 20) + b'\n//end', 'CM'),
    'split.rs': (b' ' * 65535 + b'/*\na\n*/', 'MMM'),
    'raw.rs': (b'let a = r##"\n/*\n"##;\n// end', 'CCCM'),
    'raw.go': (b's := `\n//\n\n`', 'CCBC'),
    'bad.c': (b'/* unclosed', 'M'),
}
skip = {'utf.c': b'\xff\xfe\0', 'binary.go': b'x\0', 'unknown.h': b'abc', '.rtmenus': b'\0'}


def check(root):
    def git(*args):
        subprocess.run(['git', *args], cwd=root, check=True)

    def invoke(*args, status=0):
        p = subprocess.run([exe, '--profile', 'core-v1', '--json', *args], cwd=root,
                           capture_output=True, timeout=30)
        assert p.returncode == status, (exe, args, p.returncode, p.stderr[:500])
        if not status:
            return json.loads(p.stdout)
        return p

    git('init', '-q')
    for name, data in {**skip, **{k: v[0] for k, v in cases.items()}}.items():
        (root / name).write_bytes(data)
    (root / 'link.go').symlink_to('empty.go')
    git('add', '-f', '.')
    (root / 'alias').symlink_to('node_modules', target_is_directory=True)
    (root / 'node_modules').mkdir()
    (root / 'node_modules/untracked.go').write_text('x')
    paths = [*cases, *skip, 'link.go']
    reference = None
    assert invoke('--precheck') == {'candidates': len(paths)}
    assert invoke('--precheck', '.') == {'candidates': len(paths)}
    assert invoke('--precheck', '--', '.') == {'candidates': len(paths)}
    report = subprocess.check_output([exe, '.'], cwd=root, text=True, timeout=30)
    assert report.startswith(f'Candidates\t{len(paths)}\n'), report
    assert subprocess.check_output([exe], cwd=root, text=True, timeout=30) == report
    help_text = subprocess.check_output([exe, '--help'], text=True)
    assert 'Usage: floc --show-lang' in help_text
    assert 'floc [--profile' in help_text
    version = subprocess.check_output([exe, '--version'], text=True).strip()
    assert re.fullmatch(r'floc \d+\.\d+\.\d+', version), version
    invoke('.', 'scan', status=2)
    invoke('--=other', status=2)
    invoke('--help=bad', status=2)
    invoke('--workers', '9', status=2)
    assert not invoke('--max-files', '2', status=1).stdout
    invoke('--max-files', '500001', status=2)
    invoke('--tree', '--manifest', 'paths', status=2)
    invoke(str(root.parent), status=1)
    for w in ('1', '8'):
        random.Random(int(w)).shuffle(paths)
        (root / 'paths').write_bytes(b''.join(p.encode()+b'\0' for p in paths + paths[:1]))
        for source in ([], ['--manifest', 'paths']):
            got = invoke('--verify', '--by-file', '--workers', w, *source)
            assert got['skipped'] == dict(binary=1, encoding=1, language=2, nonregular=1, error=0), got
            assert [v['path'] for v in got['files']] == sorted(cases)
            for v in got['files']:
                data, labels = cases[v['path']]
                assert [v[k] for k in ('code','comment','blank','bytes')] == [
                    labels.count('C'), labels.count('M'), labels.count('B'), len(data)], v
            if reference is None:
                reference = got
            assert got == reference, (exe, got)
    assert invoke('--tree')['languages'] == reference['languages']
    for invalid in [b'../outside.c\0', b'alias/untracked.go\0', b'empty.go',
                    b'.git/config\0', b'a'*4097 + b'\0', b'/abs.c\0', b'\xff.c\0']:
        (root / 'paths').write_bytes(invalid)
        assert not invoke('--manifest', 'paths', status=1).stdout
    (root / 'paths').write_bytes(b'empty.go\0missing.c\0')
    partial = json.loads(invoke('--by-file', '--manifest', 'paths', status=1).stdout)
    assert partial['skipped']['error'] == 1
    assert [row['path'] for row in partial['files']] == ['empty.go']
    (root / 'empty.go').write_bytes(b'// edited')
    assert invoke()['languages']['Go']['comment'] == reference['languages']['Go']['comment'] + 1
    (root / 'empty.go').write_bytes(b'')
    scan_root = root / 'scan'
    scan_root.mkdir()
    (scan_root / 'main.go').write_text('package main\n')
    assert invoke('--tree', '--precheck', 'scan') == {'candidates': 1}


with tempfile.TemporaryDirectory() as tmp:
    check(Path(tmp))
print('CLI contract passed')
