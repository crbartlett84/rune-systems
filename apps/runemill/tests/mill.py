#!/usr/bin/env python3
"""Runs the real program against real videos. Needs ffmpeg. Use: python3 tests/mill.py path/to/runemill"""
import json, os, shutil, signal, subprocess, sys, tempfile, time, urllib.error, urllib.request
EXE = os.path.abspath(sys.argv[1]); T = tempfile.mkdtemp(prefix='runemill-'); os.chmod(T, 0o755); I, O, C = T + '/in', T + '/out', T + '/cfg'; PORT = 18420; good = 0
for d in (I, O, C): os.mkdir(d)
def ff(*a): subprocess.run(['ffmpeg', '-v', 'error', '-y', *a], check=True)
def video(p, secs=6, size='640x360', extra=()): os.makedirs(os.path.dirname(p), exist_ok=True); ff('-f', 'lavfi', '-i', f'testsrc2=s={size}:r=24:d={secs}', '-f', 'lavfi', '-i', f'sine=d={secs}', '-c:v', 'mpeg4', '-c:a', 'ac3', '-metadata:s:a:0', 'language=eng', *extra, p)
def ok(what, x, more=''):
    global good
    if not x: print('FAILED:', what, more); stop(); sys.exit(1)
    good += 1; print('ok  ', what)
srv = None
def start(**env):
    global srv; srv = subprocess.Popen([EXE], env={**os.environ, 'RUNEMILL_HOME': C, 'RUNEMILL_FOLDERS': f'{I}:{O}', 'PORT': str(PORT), **env}, stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT)
    until(lambda: subprocess.run([EXE, 'health'], env={**os.environ, 'PORT': str(PORT)}).returncode == 0, 'it starts', 10)
def stop(how=signal.SIGTERM):
    if srv and srv.poll() is None: srv.send_signal(how); srv.wait(10)
def ask(path, body=None, head={}):
    r = urllib.request.Request(f'http://127.0.0.1:{PORT}/api/{path}', None if body is None else json.dumps(body).encode(), {} if body is None else {'content-type': 'application/json', 'x-rune': '1', **head}); r.headers.update({k.capitalize(): v for k, v in head.items()})
    try:
        with urllib.request.urlopen(r) as a: return a.status, json.load(a), a.headers
    except urllib.error.HTTPError as e: return e.code, json.loads(e.read() or b'{}'), e.headers
S = lambda: ask('state')[1]
def until(f, what, secs=60):
    t = time.time()
    while time.time() - t < secs:
        try:
            v = f()
            if v: return v
        except (OSError, KeyError, IndexError): pass
        time.sleep(.2)
    ok(what, False, 'took too long')
idle = lambda: (lambda s: not s['running'] and not s['waiting'])(S())
def left_over(): return [f for d, _, fs in os.walk(O) for f in fs if f.endswith('.part')]
def ffmpegs(): return subprocess.run(['pgrep', '-f', f'ffmpeg.*{T}'], capture_output=True).stdout.split()

start(); quick = {'at_once': 1, 'engine': 'cpu', 'hours': None, 'settle': 5}; ask('settings', quick)
line = {'id': '', 'name': 'Shows', 'input': I, 'output': O + '/car', 'preset': 'car', 'on': True, 'after': 'keep'}
# What it must refuse
r = urllib.request.Request(f'http://127.0.0.1:{PORT}/api/pause', b'{"on":true}', {'content-type': 'application/json'})
try: urllib.request.urlopen(r); ok('needs its header', False)
except urllib.error.HTTPError as e: ok('needs its header', e.code == 403)
for bad in ('/etc', I + '/../..', '/', 'in'): ok(f'keeps out of {bad.replace(T, "")}', ask('line', {**line, 'input': bad})[0] == 400)
os.symlink('/etc', I + '/way-out'); ok('doesn\'t follow a link out', ask('browse?path=' + I + '/way-out')[0] == 400); os.remove(I + '/way-out')
ok('output inside input is refused', ask('line', {**line, 'output': I + '/done'})[0] == 400)
# Watching
video(I + '/Show/S01E01.mkv'); part = I + '/Show/S01E02.mkv'; whole = open(I + '/Show/S01E01.mkv', 'rb').read(); f = open(part, 'wb'); f.write(whole[:100000]); f.flush()
code, v, _ = ask('line', line); ok('takes a folder', code == 200, v); lid = v['id']; ok('a loop back is refused', ask('line', {**line, 'input': O, 'output': I + '/x'})[0] == 400)
t = time.time()
while time.time() - t < 14: f.write(whole[100000:100001] * 1000); f.flush(); time.sleep(1)
s = S(); ok('converts the finished one', s['done_count'] == 1, s); ok('waits for the one still copying', s['lines'][0]['arriving'] == 1 and s['ended_count'] == 1); f.close(); open(part, 'wb').write(whole); until(lambda: S()['done_count'] == 2, 'then converts it', 40)
ok('keeps folders', os.path.exists(O + '/car/Show/S01E01.mp4')); ok('leaves the originals', open(part, 'rb').read() == whole)
# Again replaces rather than piles up
j = S()['ended'][0]['id']; ask(f'job/{j}/again', {}); until(idle, 'again'); time.sleep(.5); ok('doing one again replaces it', len(os.listdir(O + '/car/Show')) == 2, os.listdir(O + '/car/Show')); ask(f'line/{lid}/redo', {}); until(lambda: S()['running'] or S()['waiting'], 'goes through the folder again', 40); until(idle, 'redo'); ok('and the whole folder too', len(os.listdir(O + '/car/Show')) == 2, os.listdir(O + '/car/Show'))
# Someone else's file is never written over
video(I + '/Show/Mine.mkv', 2); open(O + '/car/Show/Mine.mp4', 'w').write('precious'); until(lambda: any('Mine' in j['source'] and j['state'] == 'done' for j in S()['ended']), 'a clash', 40); ok('never writes over a file it didn\'t make', open(O + '/car/Show/Mine.mp4').read() == 'precious' and os.path.exists(O + '/car/Show/Mine (mkv).mp4'))
# Stopping
video(I + '/Long.mkv', 240, '1280x720'); until(lambda: S()['running'] and S()['running'][0]['done'] > 0.02, 'a long one', 40); j = S()['running'][0]['id']; ask(f'job/{j}/stop', {}); time.sleep(1); ok('stop really stops', not ffmpegs() and not left_over() and S()['ended'][0]['state'] == 'stopped', S()['ended'][0]); time.sleep(12); ok('and it doesn\'t start by itself again', not S()['running'])
# Cut off politely, then by pulling the plug
ask(f'job/{j}/again', {}); until(lambda: S()['running'] and S()['running'][0]['done'] > 0.02, 'going', 30); stop(); ok('shutting down leaves nothing running or half made', not ffmpegs() and not left_over()); start(); until(lambda: S()['running'] and S()['running'][0]['done'] > 0.02, 'carries on after a restart', 30); ok('carries on after a restart', True); time.sleep(1); stop(signal.SIGKILL); time.sleep(.5); ok('pulling the plug takes ffmpeg with it', not ffmpegs()); start(); until(lambda: S()['running'], 'recovers', 30); ok('starts it over after the plug is pulled', True); ask('pause', {'on': True}); ask(f'job/{j}/stop', {}); time.sleep(1); ok('tidies what the plug left', not left_over(), left_over())
video(I + '/Later.mkv', 2); until(lambda: S()['waiting'], 'queues while paused', 40); time.sleep(2); ok('paused means paused', not S()['running']); ask('pause', {'on': False}); until(idle, 'carries on')
# Deleting originals
os.mkdir(I + '2'); shutil.rmtree(I + '2'); os.mkdir(O + '/drop'); ok('a second folder', ask('line', {**line, 'input': O + '/drop', 'output': O + '/dropped', 'after': 'delete'})[0] == 200); video(O + '/drop/Good.mkv', 3); b = open(O + '/drop/Good.mkv', 'rb').read(); open(O + '/drop/Bad.mkv', 'wb').write(b[:len(b) // 3]); until(lambda: S()['done_count'] and any('Bad' in j['source'] for j in S()['ended']) and any('Good' in j['source'] for j in S()['ended']), 'both', 60); time.sleep(.5)
ok('a checked original is deleted when asked', not os.path.exists(O + '/drop/Good.mkv') and os.path.exists(O + '/dropped/Good.mp4')); bad = next(j for j in S()['ended'] if 'Bad' in j['source']); ok('a failed one is kept', bad['state'] == 'done' or os.path.exists(O + '/drop/Bad.mkv'), bad); ok('a damaged one is noticed', bad['state'] == 'failed', bad)
# Presets
code, v, _ = ask('preset', {**next(p for p in S()['presets'] if p['id'] == 'car'), 'id': '', 'name': 'Mine', 'max_height': 480}); ok('saves a preset', code == 200, v); pid = v['id']; ask('line', {**line, 'id': lid, 'preset': pid}); ok('won\'t remove one in use', ask(f'preset/{pid}/remove', {})[0] == 400); ok('names stay apart', ask('preset', {**S()['presets'][0], 'id': '', 'name': 'mine'})[0] == 400)
# Restarting forgets nothing
n = S()['ended_count']; stop(); start(RUNEMILL_PASSWORD='hunter two'); ok('locked without the password', ask('state')[0] == 401 and ask('pause', {'on': True})[0] == 401 and ask('browse')[0] == 401); ok('a wrong password is refused', ask('sign-in', {'password': 'x'})[0] == 401); code, _, h = ask('sign-in', {'password': 'hunter two'}); k = h['set-cookie'].split(';')[0]; ok('the right one works', code == 200); s = ask('state', None, {'cookie': k})[1]; ok('everything is remembered', s['ended_count'] == n and len(s['lines']) == 2 and any(p['name'] == 'Mine' for p in s['presets'])); time.sleep(12); ok('and nothing is done twice', ask('state', None, {'cookie': k})[1]['ended_count'] == n); stop()
# Damaged settings
open(C + '/jobs.json', 'w').write('{"half'); start(); ok('a damaged list is set aside, not fatal', S()['ended_count'] == 0 and os.path.exists(C + '/jobs.broken')); stop()
# Handing over from root
if os.geteuid() == 0:
    shutil.rmtree(C); os.mkdir(C); shutil.rmtree(O); os.mkdir(O); os.chown(O, 1234, 1235); start(PUID='1234', PGID='1235'); ask('settings', quick); ask('add', {'paths': [I + '/Show/Mine.mkv'], 'output': O, 'preset': 'car'}); until(lambda: S()['ended_count'], 'one as someone else'); st = os.stat(O + '/Mine.mp4'); ok('files belong to PUID and PGID', (st.st_uid, st.st_gid) == (1234, 1235)); ok('and it isn\'t root any more', 'Uid:\t1234' in open(f'/proc/{srv.pid}/status').read()); os.chown(O, 0, 0); os.chmod(O, 0o755); ask('add', {'paths': [I + '/Later.mkv'], 'output': O, 'preset': 'car'}); until(lambda: S()['ended_count'] == 2, 'refused'); e = S()['ended'][0]; ok('says when it isn\'t allowed to write', e['state'] == 'failed' and 'PUID' in e['error'], e); stop()
shutil.rmtree(T); print(f'All {good} checks passed.')
