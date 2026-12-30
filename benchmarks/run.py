"""Sequential Rust CLI measurements. Run from repo root after make test."""
import argparse
import csv
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument('roots', type=Path, nargs='+')
parser.add_argument('--runs', type=int, default=3)
parser.add_argument('--warmups', type=int, default=1)
parser.add_argument('--probe', action='store_true', help='single runs for scaling and manifest RSS')
parser.add_argument('--workers', type=int, default=4)
parser.add_argument('--out', type=Path, default=Path('benchmarks'))
args = parser.parse_args()
exe = Path('bin/floc-rust')
if args.runs < 1 or args.warmups < 0:
    parser.error('expected positive runs and nonnegative warmups')
args.out.mkdir(parents=True, exist_ok=True)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def canonical(report):
    return digest(json.dumps(report, sort_keys=True).encode())


def measure(command):
    with tempfile.TemporaryFile() as output, tempfile.TemporaryFile() as errors:
        start = time.perf_counter_ns()
        with subprocess.Popen(command, stdout=output, stderr=errors) as p:
            _, status, usage = os.wait4(p.pid, 0)
            wall = time.perf_counter_ns() - start
            p.returncode = os.waitstatus_to_exitcode(status)
            if p.returncode:
                errors.seek(0)
                raise RuntimeError(command, p.returncode, errors.read(1000))
        output.seek(0)
        cpu = usage.ru_stime + usage.ru_utime
        rss = usage.ru_maxrss / (1024**2 if sys.platform == 'darwin' else 1024)
        return json.load(output), round(wall/1e6, 3), round(cpu*1000, 3), round(rss, 3)


def run(root, tmp):
    def git(*args):
        return subprocess.check_output(['git', '-C', root, *args])

    def command(w, *flags):
        return [exe, 'scan', '--json', '--workers', str(w), *source, *flags, root]

    source = []
    print(root.name, measure(command(1, '--precheck'))[0], flush=True)
    paths = git('ls-files', '-z', '--cached', '--deduplicate', '--', '.')
    prefix = args.out / f'{root.name}-all-{args.workers}'
    if args.probe:
        expected = json.loads(Path(f'{prefix}.json').read_text())
        if digest(paths) != expected['paths']:
            raise ValueError('tracked paths changed')
        report = measure(command(4, '--by-file'))[0]
        if canonical(report['files']) != expected['rows']:
            raise ValueError('file results changed')
        manifest = tmp / 'paths'
        manifest.write_bytes(b''.join(r['path'].encode()+b'\0' for r in report['files']))
        with (args.out / f'{root.name}-all-probe.csv').open('w') as stream:
            writer = csv.writer(stream, lineterminator='\n')
            writer.writerow(['mode', 'workers', 'binary', 'wall_ms', 'cpu_ms', 'rss_mib'])
            for mode, workers in [('git', 1), ('git', 2), ('git', 8), ('manifest', 4)]:
                if mode == 'manifest':
                    source = ['--manifest', manifest]
                result, *values = measure(command(workers))
                if result['languages'] != expected['summary']['languages']:
                    raise ValueError('different language totals', exe, mode)
                writer.writerow([mode, workers, exe, *values])
                stream.flush()
                print(root.name, mode, workers, exe, *values, flush=True)
        return
    metadata = dict(revision=git('rev-parse', 'HEAD').decode().strip(), paths=digest(paths),
                    rust_sha256=digest(exe.read_bytes()))
    with Path(f'{prefix}.csv').open('w') as stream:
        writer = csv.writer(stream, lineterminator='\n')
        writer.writerow(['trial', 'wall_ms', 'cpu_ms', 'rss_mib'])
        for i in range(-args.warmups, args.runs):
            report, *values = measure(command(args.workers))
            if report != metadata.setdefault('summary', report):
                raise ValueError('unstable counts')
            writer.writerow([i, *values])
            stream.flush()
            print(root.name, i, *values, flush=True)
    for w in (1, 8):
        report = measure(command(w, '--by-file'))[0]
        checksum = canonical(report.pop('files'))
        if metadata.setdefault('rows', checksum) != checksum or report != metadata['summary']:
            raise ValueError('per-file mismatch', report)
    Path(f'{prefix}.json').write_text(json.dumps(metadata, indent=2)+'\n')


with tempfile.TemporaryDirectory() as tmp:
    for root in args.roots:
        run(root, Path(tmp))
