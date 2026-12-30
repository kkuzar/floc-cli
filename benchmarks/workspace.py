"""Validate a folder of sibling Git worktrees without recursing into plain directories."""
import argparse
import json
import os
import subprocess
from pathlib import Path

parser = argparse.ArgumentParser()
parser.add_argument('folder', type=Path)
parser.add_argument('--run', action='store_true', help='count files after preflight')
args = parser.parse_args()


def scan(repo, *flags):
    return json.loads(subprocess.check_output(['bin/floc-rust', 'scan', '--json', *flags, repo]))


repos = []
with os.scandir(args.folder) as entries:
    for number, entry in enumerate(entries, 1):
        if number > 10000:
            raise SystemExit('Too many direct children')
        if entry.is_dir(follow_symlinks=False) and (Path(entry.path) / '.git').exists():
            repos.append(Path(entry.path))
total = 0
for repo in sorted(repos):
    candidates = scan(repo, '--precheck')['candidates']
    total += candidates
    print(repo.name, candidates, flush=True)
    if total > 2_000_000:
        raise SystemExit('Workspace exceeds two million candidates')
print(len(repos), 'repositories,', total, 'tracked candidates', flush=True)
if args.run:
    count = 0
    for repo in sorted(repos):
        result = scan(repo)
        included = sum(v['files'] for v in result['languages'].values())
        print(repo.name, included, 'counted files', flush=True)
        count += included
    print(count, 'counted files total')
