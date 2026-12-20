"""Compare CLI output against the corpus. Run with a path to the executable."""
import subprocess
import sys
from pathlib import Path

root = Path(__file__).resolve().parent
rows = (root / 'expected.tsv').read_text(encoding='utf-8').splitlines()
for mode in ('auto', 'manual'):
    failed = []
    total = 0
    for row in rows:
        key, label, *names = row.split('\t')
        args = [sys.argv[1]]
        if mode == 'manual':
            if label == '-':
                continue
            args.extend(['--encoding', label])
        total += 1
        result = subprocess.run(args + [str(root / (key + '.zip'))], capture_output=True, encoding='utf-8')
        if result.returncode or result.stdout.splitlines()[1:] != names:
            failed.append(key)
            print(key, result.stderr.strip() or result.stdout.strip())
    print(f'{mode}: {total - len(failed)}/{total}')
    if '--auto-only' in sys.argv:
        break
