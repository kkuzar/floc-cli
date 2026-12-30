"""Check the embedded inventory and representative default scans."""
import json
import subprocess
import sys
import tempfile
from pathlib import Path

exe = Path(__file__).resolve().parents[1] / 'bin/floc-rust'
listing = subprocess.check_output([exe, '--show-lang'], text=True).splitlines()
rules = {name: set(keys.split()) for name, keys in (line.split('\t') for line in listing)}
assert len(rules) == len(listing) >= 400
if '--cloc' in sys.argv:
    baseline = subprocess.check_output(['cloc', '--show-lang'], text=True).splitlines()[2:]
    for entry in baseline:
        name, keys = entry[:-1].rsplit(' (', 1)
        assert set(keys.split(', ')) <= rules[name.strip()], entry
    suffixes = {key for entry in baseline for key in entry[:-1].rsplit(' (', 1)[1].split(', ')}
    print(f'Covered all {len(baseline)} cloc entries and {len(suffixes)} different suffixes')

suffixes = {key for keys in rules.values() for key in keys if not key.startswith(('!', '@'))}
with tempfile.TemporaryDirectory() as tmp:
    for i, key in enumerate(sorted(suffixes)):
        (Path(tmp) / f'sample{i}.{key}').write_text('x\n')
    # Ambiguous suffixes require representative contents to select each rule.
    for name, first in {
        'objc.m': '#import "test.h"', 'coq.v': 'Theorem t : True.',
        'trace.d': '#!/usr/sbin/dtrace -s', 'rules.pro': '-keep class Example',
        'translations.ts': '<TS version="2.1">', 'Jamfile': 'Echo hello ;',
        'script': '#!/usr/bin/bc', 'program.il': '.assembly foo {}',
        'functions.il': 'procedure(test() t)', 'math.m': ':- module demo.',
        'numeric.m': '#!/usr/bin/octave', 'example.pp': 'class example {}',
    }.items():
        (Path(tmp) / name).write_text(first + '\n')
    check = json.loads(subprocess.check_output([exe, 'scan', '--tree', '--json', tmp]))
    assert not any(check['skipped'].values()), check['skipped']
    assert rules.keys() == check['languages'].keys(), rules.keys() - check['languages'].keys()

samples = {
    'main.cpp': ('C++', '// note\nint x;'),
    'include.hpp': ('C/C++ Header', '/* header */\n#define X 1'),
    'main.js': ('JavaScript', '// x\nconst x = `/*`;'),
    'tool.ts': ('TypeScript', '// x\nconst n: number = 1;'),
    'locale.ts': ('Qt Linguist', '<!-- note -->\n<TS version="2.1">'),
    'main.m': ('Objective-C', '// note\n#import "a.h"'),
    'model.m': ('MATLAB', '% example\nx = 2;'),
    'main.java': ('Java', '// note\nclass Main {}'),
    'a.cs': ('C#', '// note\nclass A {}'),
    'a.sh': ('Bourne Shell', '# note\necho ok'),
    'tool': ('Bourne Again Shell', '#!/usr/bin/env bash\necho ok'),
    'CMakeLists.txt': ('CMake', '# build\nproject(example)'),
    'Dockerfile': ('Dockerfile', '# image\nFROM scratch'),
    'Makefile': ('make', '# test\nall:'),
    'board.dtsi': ('Device Tree', '/* board */\n#include "base.dtsi"'),
    'light.usf': ('Unreal Shader', '// note\nfloat x;'),
    'speed.ispc': ('ISPC', '// note\nint x;'),
    'app.rb': ('Ruby', '# note\nputs 1'),
    'query.sql': ('SQL', '-- note\nSELECT 1;'),
    'site.html': ('HTML', '<!-- note -->\n<p>text</p>'),
    'split.css': ('CSS', ' ' * 8191 + '/* note */\np {}'),
    'doc.md': ('Markdown', '<!-- note -->\n# title'),
    'a.go': ('Go', '// note\npackage main'),
}

with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    for name, (_, data) in samples.items():
        (root/name).write_text(data + '\r\n\n')
    def scan(*flags):
        return json.loads(subprocess.check_output([exe, 'scan', '--tree', '--json', '--by-file', *flags, root]))
    report = scan()
    assert len(report['files']) == len(samples)
    for row in report['files']:
        assert row['language'] == samples[row['path']][0], row
        assert row['code'] == row['comment'] == row['blank'] == 1, row
    assert list(scan('--profile', 'core-v1')['languages']) == ['Go']
    assert scan('--language', 'Text')['languages']['Text']['files'] == len(samples)
print(f'{len(rules)} language and format entries, {len(samples)} automatic detection fixtures passed')
