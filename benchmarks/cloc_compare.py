"""Run from the checkout root with one or more Git worktree paths."""
import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import time
from collections import Counter
from pathlib import Path

rust = Path('bin/floc-rust').resolve()
fields = ('code', 'comment', 'blank')


def measure(cmd, root):
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        start = time.perf_counter()
        with subprocess.Popen(cmd, cwd=root, stdout=out, stderr=err) as p:
            _, status, usage = os.wait4(p.pid, 0)
            wall = time.perf_counter() - start
            p.returncode = os.waitstatus_to_exitcode(status)
        err.seek(0)
        warnings = err.read()
        if warnings:
            print(cmd[0], 'stderr lines', len(warnings.splitlines()), warnings[:180], flush=True)
        if p.returncode:
            raise subprocess.CalledProcessError(p.returncode, cmd, stderr=warnings)
        out.seek(0)
        report = json.load(out)
    stats = dict(wall_s=round(wall, 3), cpu_s=round(usage.ru_utime+usage.ru_stime, 3),
                 rss_mib=round(usage.ru_maxrss / (2**20 if sys.platform == 'darwin' else 1024), 2))
    if 'SUM' in report:
        total = report['SUM']
        stats.update(files=total['nFiles'], **{k: total[k] for k in fields})
    else:
        stats.update({k: sum(v[k] for v in report['languages'].values()) for k in ('files', *fields)})
    print(root.name, *cmd, stats, flush=True)
    return report, stats


def compare(root, tmp):
    name = root.name
    mode = 'cloc-aligned' if args.aligned else 'cloc'
    target = Path('benchmarks') / f'{name}-{mode}.json'
    ref = json.loads(Path(f'benchmarks/{name}-git-4.json').read_text())
    base = [rust, 'scan', '--profile', 'core-v1', '--workers', '4', '--json']
    subprocess.run([*base, '--precheck'], cwd=root, check=True)
    paths = subprocess.check_output(['git', 'ls-files', '-z', '--cached', '--deduplicate', '--', '.'], cwd=root)
    if hashlib.sha256(paths).hexdigest() != ref['paths']:
        raise ValueError('tracked paths changed')
    result = dict(cloc_version=subprocess.check_output(['cloc','--version'], text=True).strip(),
                  rust_sha256=hashlib.sha256(rust.read_bytes()).hexdigest(), paths=ref['paths'])
    report, result['git_rust'] = measure(base, root)
    if report != ref['summary']:
        raise ValueError('counts changed')
    selected = subprocess.check_output([*base, '--by-file'], cwd=root, stderr=subprocess.DEVNULL)
    rows = json.loads(selected)['files']
    if hashlib.sha256(json.dumps(rows, sort_keys=True).encode()).hexdigest() != ref['rows']:
        raise ValueError('per-file counts changed')
    if args.aligned:
        rows = [r for r in rows if r['bytes']]
    expected = {r['path']: r for r in rows}
    if any('\n' in p or '\r' in p for p in expected):
        raise ValueError('cloc cannot read these paths from a line-oriented list')
    nul, txt = tmp/'files.nul', tmp/'files.txt'
    txt.write_text(''.join(p+'\n' for p in expected))
    nul.write_bytes(txt.read_bytes().replace(b'\n', b'\0'))
    result['manifest_sha256'] = hashlib.sha256(nul.read_bytes()).hexdigest()

    def rust_run():
        report, stats = measure([*base, '--manifest', nul, '--by-file'], root)
        if report['files'] != rows:
            raise ValueError('Rust selection changed')
        return stats

    def cloc_run(count):
        cmd = ['cloc', '--json', '--by-file', '--skip-uniqueness', f'--list-file={txt}']
        if count > 1:
            cmd.append(f'--processes={count}')
        if args.aligned:
            cmd.append('--docstring-as-code')
        report, stats = measure(cmd, root)
        got = {p.removeprefix('./'): v for p, v in report.items() if p not in ('header', 'SUM')}
        common = got.keys() & expected.keys()
        stats.update(missing=len(expected.keys()-got.keys()), extra=len(got.keys()-expected.keys()),
                     different=sum(any(got[p][k] != expected[p][k] for k in fields) for p in common),
                     different_physical=sum(sum(got[p][k] for k in fields) != sum(expected[p][k] for k in fields) for p in common))
        if args.aligned:
            if stats['missing'] or stats['extra'] or stats['different_physical']:
                raise ValueError('aligned files or physical lines differ', stats)
            stats['differences_by_language'] = dict(Counter(
                expected[p]['language'] for p in sorted(common)
                if any(got[p][k] != expected[p][k] for k in fields)))
        print('coverage', stats, flush=True)
        return stats

    if args.aligned:
        result['pairs'] = []
        for i in range(3):
            pair = {}
            for tool in (('rust', 'cloc') if i % 2 == 0 else ('cloc', 'rust')):
                pair[tool] = rust_run() if tool == 'rust' else cloc_run(4)
            result['pairs'].append(pair)
            target.write_text(json.dumps(result, indent=2)+'\n')
        return
    result['manifest_rust'] = rust_run()
    for count in (1, 4):
        result[f'manifest_cloc_{count}'] = cloc_run(count)
        target.write_text(json.dumps(result, indent=2)+'\n')
    report, result['git_cloc'] = measure(['cloc', '--json', '--vcs=git', '.'], root)
    result['git_cloc_languages'] = len(report)-2
    target.write_text(json.dumps(result, indent=2)+'\n')


parser = argparse.ArgumentParser()
parser.add_argument('--aligned', action='store_true', help='three pairs, nonempty files, docstrings as code')
parser.add_argument('roots', nargs='+')
args = parser.parse_args()
with tempfile.TemporaryDirectory() as folder:
    for arg in args.roots:
        compare(Path(arg).resolve(), Path(folder))
