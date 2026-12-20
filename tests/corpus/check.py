"""Compare CLI output against the corpus. Run with a path to the executable."""
import subprocess
import sys
from pathlib import Path

root = Path(__file__).resolve().parent
rows = (root / 'expected.tsv').read_text(encoding='utf-8').splitlines()
for mode in ('auto', 'manual'):
    failed = []
    warnings = []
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
        if '歧义' in result.stderr:
            warnings.append(key)
        if result.returncode or result.stdout.splitlines()[1:] != names:
            failed.append(key)
            print(key, result.stderr.strip(), result.stdout.strip(), 'expected:', names)
    print(f'{mode}: {total - len(failed)}/{total}')
    print(f'  ambiguity warnings: {len(warnings)}', *warnings)
    if '--auto-only' in sys.argv:
        break
