#!/usr/bin/env python3
"""Comparable probes on identical disposable fixtures.
Usage: measure.py OUTPUT [BASE_PROBE CANDIDATE_PROBE [BASE_CLI CANDIDATE_CLI]]
Build both probes with identical instrumentation, compiler and release settings.
WIRDO_BENCH_SAMPLES defaults to 15. Paired runs alternate AB/BA by default.
"""
import hashlib
import json
import os
import pathlib
import platform
import re
import subprocess
import sys
import tempfile
import time

out = pathlib.Path(sys.argv[1]); out.mkdir(parents=True, exist_ok=True)
project = pathlib.Path(__file__).resolve().parents[1]
candidate = pathlib.Path(sys.argv[3]).resolve() if len(sys.argv) > 3 else project / 'target/release/examples/performance'
variants = [('after', candidate, pathlib.Path(sys.argv[5]).resolve() if len(sys.argv) > 5 else None)]
if len(sys.argv) > 2:
    variants.insert(0, ('before', pathlib.Path(sys.argv[2]).resolve(), pathlib.Path(sys.argv[4]).resolve() if len(sys.argv) > 4 else None))
def sha(path): return hashlib.sha256(path.read_bytes()).hexdigest()
if len(variants) == 2 and sha(variants[0][1]) == sha(variants[1][1]):
    raise SystemExit('Distinct baseline/candidate probe binaries are required.')
repeats = int(os.environ.get('WIRDO_BENCH_REPEATS', '2' if len(variants) == 2 else '1'))
assert 1 <= repeats <= 4
env = os.environ.copy()
for key in ['GIT_DIR', 'GIT_WORK_TREE', 'GIT_COMMON_DIR', 'GIT_INDEX_FILE', 'GIT_OBJECT_DIRECTORY', 'GIT_ALTERNATE_OBJECT_DIRECTORIES', 'GIT_NAMESPACE', 'GIT_CONFIG_COUNT']:
    env.pop(key, None)
env.update(GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL=os.devnull)
report = {'platform': platform.platform(), 'rustc': subprocess.check_output(['rustc', '--version'], text=True, env=env).strip(), 'git': subprocess.check_output(['git', '--version'], text=True, env=env).strip(), 'probe_source_sha256': sha(project/'examples/performance.rs'), 'cache_conditions': 'Fresh TUI process for each ready-frame sample; OS caches uncontrolled. Fixture creation and preceding samples touch data. No physical cold-disk claim.', 'sequence': 'AB then BA on each identical fixture', 'runs': []}
def save(): (out/'environment.json').write_text(json.dumps(report, indent=2)+'\n')
def git(root, *args, data=None):
    return subprocess.run(['git', '-C', str(root), *args], input=data, env=env, check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE).stdout
def snapshot(root):
    return (git(root,'rev-parse','HEAD'), git(root,'ls-files','--stage','-z'), hashlib.sha256(git(root,'diff','--binary','--no-ext-diff','--no-textconv')).hexdigest())
with tempfile.TemporaryDirectory(prefix='wirdo-measure-') as directory:
    for name, commits, files in [('small',20,10),('history',3000,10),('files',20,3000)]:
        root = pathlib.Path(directory)/name; root.mkdir()
        git(root,'init','-q','--initial-branch=main'); git(root,'config','core.autocrlf','false')
        stream = bytearray()
        for n in range(commits):
            body = f'base {n}\n'.encode()
            stream.extend(f'commit refs/heads/main\ncommitter Probe <probe@example.invalid> {1700000000+n} +0000\ndata 9\nfixture!\n'.encode())
            stream.extend(f'M 100644 inline base\ndata {len(body)}\n'.encode()+body+b'\n')
            if n == 0:
                detail = ''.join(f'base line {i} — текст\n' for i in range(30000)).encode()
                stream.extend(f'M 100644 inline zz-large-detail\ndata {len(detail)}\n'.encode()+detail+b'\n')
            stream.extend(b'\n')
        git(root,'fast-import','--quiet',data=stream); git(root,'reset','--hard','HEAD')
        for n in range(files): (root/f'file-{n:05}').write_text('changed\n'*100)
        git(root,'add','--all')
        for n in range(files): (root/f'file-{n:05}').write_text('pending\n'*100)
        (root/'zz-large-detail').write_text(''.join(f'pending line {n} — текст\n' for n in range(30000)))
        expected = snapshot(root)
        for repeat in range(repeats):
            sequence = variants if repeat % 2 == 0 else list(reversed(variants))
            for label, probe, cli in sequence:
                command = [str(probe),str(root)] + ([str(cli)] if cli else [])
                if sys.platform == 'darwin': command = ['/usr/bin/time','-l',*command]
                started = time.monotonic(); load = os.getloadavg() if hasattr(os,'getloadavg') else None
                result = subprocess.run(command, text=True, capture_output=True, env=env)
                prefix = f'{name}-{repeat}-{label}'
                (out/f'{prefix}.jsonl').write_text(result.stdout); (out/f'{prefix}-resources.txt').write_text(result.stderr)
                rss = re.search(r'(\d+)\s+maximum resident set size',result.stderr)
                item = {'case': name, 'repeat': repeat, 'variant': label, 'probe_binary_sha256': sha(probe), 'cli_binary_sha256': sha(cli) if cli else None, 'load_before': load, 'load_after': os.getloadavg() if hasattr(os,'getloadavg') else None, 'elapsed_seconds': time.monotonic()-started, 'exit_code': result.returncode, 'probe_max_rss_bytes_macos': int(rss[1]) if rss else None, 'probes': [json.loads(s) for s in result.stdout.splitlines() if s.startswith('{')]}
                report['runs'].append(item); save()
                result.check_returncode()
                assert snapshot(root) == expected, 'Probe changed repository data/index/HEAD'
                print(name, repeat, label, 'completed', flush=True)
