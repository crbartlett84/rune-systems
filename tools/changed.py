#!/usr/bin/env python3
"""Which apps a push can have changed, as a JSON list for the GitHub checks.

An app counts as changed when something in its own folder did, in a shared crate it uses, or in the exact version of
anything it's built from. When there's any doubt, that's all of them.

    tools/changed.py <the commit before>
"""
import json, os, subprocess, sys, tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# A change to one of these can change anything.
EVERYTHING = ('Cargo.toml', '.github/', 'tools/changed.py', '.dockerignore', '.cargo/', 'rust-toolchain', 'LICENSE')
# These are tested against each other.
TOGETHER = {'runehearth-windows': {'runehearth'}, 'runehearth': {'runehearth-windows'}}

def git(*a): return subprocess.run(['git', '-C', ROOT, *a], capture_output=True, text=True, check=True).stdout
def words(path):
    """Pictures, readmes and what makes the Store package aren't built into anything."""
    return path.endswith('/README.md') or '/store/' in path or '/' not in path and path.endswith('.md') or '/docs/' in path
def used(lock):
    """For each package here: everything it's built from, with versions, and which of those are here too."""
    all_ = tomllib.loads(lock)['package']; by = {}
    for p in all_:
        for k in (p['name'], f"{p['name']} {p['version']}"): by.setdefault(k, []).append(p)
        by[f"{p['name']} {p['version']} ({p.get('source')})"] = [p]
    out = {}
    for p in (p for p in all_ if 'source' not in p):
        seen, todo = {}, [p]
        while todo:
            q = todo.pop(); k = (q['name'], q['version'], q.get('source'))
            if k in seen: continue
            seen[k] = q
            for d in q.get('dependencies', []): todo += by[d]
        out[p['name']] = ({(*k, q.get('checksum')) for k, q in seen.items() if 'source' in q}, {q['name'] for q in seen.values() if 'source' not in q})
    return out
def changed(paths, old, new, apps):
    if any(p.startswith(EVERYTHING) and p != '.github/workflows/store.yml' for p in paths): return set(apps)
    touched = {p.split('/')[1] for p in paths if p.count('/') > 1 and p.split('/')[0] in ('apps', 'crates') and not words(p)}
    a, b = used(old), used(new); hit = {x for x in apps if x not in a or a[x][0] != b[x][0] or b[x][1] & touched}
    return hit | {y for x in hit for y in TOGETHER.get(x, ())}
def main(before):
    apps = sorted(os.listdir(os.path.join(ROOT, 'apps')))
    try:
        paths = git('diff', '--name-only', '--no-renames', before, 'HEAD').split('\n')[:-1]; got = changed(paths, git('show', f'{before}:Cargo.lock'), git('show', 'HEAD:Cargo.lock'), apps)
    except Exception as e:
        # A tag, a first push, or a commit that isn't there any more.
        print(f'Checking everything: {e}', file=sys.stderr); got = apps
    return sorted(got)
if __name__ == '__main__': print(json.dumps(main(sys.argv[1] if len(sys.argv) > 1 and sys.argv[1].strip('0') else 'nothing')))
