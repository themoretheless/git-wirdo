#!/usr/bin/env python3
"""Physical ENOSPC acceptance on an isolated macOS ExFAT disk image.
Usage: python3 scripts/check_disk_full.py STASH_FAULT_TEST_BINARY OUTPUT_JSON
Build the test binary first with cargo test --test stash_faults --no-run.
Never fills the host filesystem. Requires diskutil image create blank support.
"""
import json
import hashlib
import os
import pathlib
import platform
import shutil
import subprocess
import sys
import tempfile

if sys.platform != 'darwin':
    raise SystemExit('This physical-volume probe requires macOS; use stash_faults for portable faults.')
binary = pathlib.Path(sys.argv[1]).resolve()
output = pathlib.Path(sys.argv[2])
root = pathlib.Path(tempfile.mkdtemp(prefix='wirdo-full-volume-'))
mount = root / 'mount'
attached = False
probe_env = os.environ.copy()
for key in ['GIT_DIR', 'GIT_WORK_TREE', 'GIT_COMMON_DIR', 'GIT_INDEX_FILE', 'GIT_OBJECT_DIRECTORY', 'GIT_ALTERNATE_OBJECT_DIRECTORIES', 'GIT_NAMESPACE', 'GIT_CONFIG_COUNT']:
    probe_env.pop(key, None)
probe_env.update(GIT_CONFIG_NOSYSTEM='1', GIT_CONFIG_GLOBAL=os.devnull)

def run(*args, **kwargs):
    return subprocess.run(args, check=True, capture_output=True, env=probe_env, **kwargs)

def git(*args):
    return run('git', '-C', str(repo), *args, text=True).stdout

try:
    run('diskutil', 'image', 'create', 'blank', '--size', '64M', '--fs', 'ExFAT', '--volumeName', 'WirdoFault', str(root / 'volume.raw'))
    run('diskutil', 'image', 'attach', '--nobrowse', '--mountPoint', str(mount), str(root / 'volume.raw'))
    attached = True
    repo = mount / 'repo'
    repo.mkdir()
    git('init', '-q', '--initial-branch=main')
    for key, value in [('user.name', 'Fault fixture'), ('user.email', 'fault@example.invalid'), ('commit.gpgsign', 'false'), ('core.autocrlf', 'false'), ('gc.auto', '0'), ('core.hooksPath', str(repo / '.git/empty-hooks'))]:
        git('config', key, value)
    (repo / '.git/empty-hooks').mkdir()
    for name, data in [('selected.txt', 'base\n'), ('other', 'base other\n')]:
        (repo / name).write_text(data)
    git('add', '--all'); git('commit', '-qm', 'base')
    head = git('rev-parse', 'HEAD')
    for name, data in [('selected.txt', 'staged\n'), ('other', 'other staged\n')]:
        (repo / name).write_text(data)
    git('add', '--all')
    (repo / 'selected.txt').write_text('working\n')
    (repo / 'other').write_text('other working\n')
    (repo / 'selected').mkdir()
    (repo / 'selected/u1').write_text('untracked one\n')
    (repo / 'selected/u2').write_text('untracked two\n')
    env = probe_env.copy()
    env.update(WIRDO_FAULT_ROOT=str(repo), WIRDO_FAULT_VOLUME=str(mount), WIRDO_FAULT_POINT='before-restore', WIRDO_FAULT_KIND='disk-full')
    result = subprocess.run([str(binary), '--exact', 'fault_child', '--nocapture'], env=env, capture_output=True, text=True)
    # Release only this fixture's filler before independent readback.
    (repo / '.git/space-fill').unlink(missing_ok=True)
    assert result.returncode == 0, result.stdout + result.stderr
    assert 'ENOSPC_PROVEN' in result.stdout and 'EXPECTED_FAILURE:' in result.stdout
    assert 'restoring selected tracked files failed' in result.stdout
    assert git('rev-parse', 'HEAD') == head
    assert git('show', ':other') == 'other staged\n'
    assert (repo / 'other').read_text() == 'other working\n'
    for spec, data in [('stash@{0}:selected.txt', 'working\n'), ('stash@{0}^2:selected.txt', 'staged\n'), ('stash@{0}^3:selected/u1', 'untracked one\n'), ('stash@{0}^3:selected/u2', 'untracked two\n')]:
        assert git('show', spec) == data, spec
    report = {'platform': platform.platform(), 'filesystem': 'ExFAT', 'image_size': '64M', 'fault': 'real ENOSPC before tracked restore after stash store', 'result': 'passed', 'test_binary_sha256': hashlib.sha256(binary.read_bytes()).hexdigest(), 'fault_source_sha256': hashlib.sha256(pathlib.Path('tests/stash_faults.rs').read_bytes()).hexdigest(), 'git_implementation_sha256': hashlib.sha256(pathlib.Path('crates/core/src/git/stash.rs').read_bytes()).hexdigest(), 'assertions': ['HEAD unchanged', 'unselected index/working data unchanged', 'selected index/working/untracked versions readable from recovery stash'], 'child_output': result.stdout.replace(str(repo.resolve()), '<fixture>').replace(str(repo), '<fixture>')}
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(report, indent=2) + '\n')
    print('Physical ENOSPC recovery verified:', output)
finally:
    if attached:
        eject = subprocess.run(['diskutil', 'eject', str(mount)], capture_output=True, text=True)
        if eject.returncode:
            print('Detach failed; retained isolated image for inspection:', root, file=sys.stderr)
            raise SystemExit(1)
    shutil.rmtree(root)
