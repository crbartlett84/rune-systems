"""Pretend versions of the things RuneHearth talks to: a weather service, Home Assistant, Immich, Google and a cooking site."""
import datetime as D, http.server, io, json, re, struct, threading, urllib.parse, zlib
def png(w, h, a=(30, 90, 160), b=(240, 140, 50)):
    """A real picture, made by hand so nothing needs installing."""
    rows = b''.join(b'\0' + bytes(int(a[c] + (b[c] - a[c]) * (x / w * .6 + y / h * .4)) for x in range(w) for c in range(3)) for y in range(h)); chunk = lambda t, d: struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d)); return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(rows, 6)) + chunk(b'IEND', b'')
class Server:
    """One little web server. `routes` is a list of (method, pattern, function); each function gets the request and the match, and gives (status, body)."""
    def __init__(self, port):
        self.log = []; self.dead = False; me = self
        class H(http.server.BaseHTTPRequestHandler):
            protocol_version = 'HTTP/1.1'
            def any(s):
                if me.dead: s.close_connection = True; return  # a connection kept open from before
                n = int(s.headers.get('content-length') or 0); s.body = s.rfile.read(n); u = urllib.parse.urlsplit(s.path); s.q = dict(urllib.parse.parse_qsl(u.query)); me.log.append((s.command, s.path, dict(s.headers), s.body)); code, b, kind = 404, {'message': 'no'}, None
                for m, p, f in me.routes:
                    x = re.fullmatch(p, u.path)
                    if m == s.command and x: r = f(s, x); code, b = r[0], r[1]; kind = r[2] if len(r) > 2 else None; break
                if not isinstance(b, bytes): b = json.dumps(b).encode(); kind = kind or 'application/json'
                s.send_response(code); s.send_header('content-type', kind or 'text/html'); s.send_header('content-length', str(len(b))); [s.send_header(*h) for h in getattr(s, 'extra', [])]; s.end_headers(); s.wfile.write(b)
            do_GET = do_POST = do_DELETE = any
            def log_message(s, *a): pass
        class Quiet(http.server.ThreadingHTTPServer):
            def handle_error(s, *a): pass  # someone hung up
        self.srv = Quiet(('127.0.0.1', port), H); threading.Thread(target=self.srv.serve_forever, daemon=True).start()
    def stop(self): self.dead = True; self.srv.shutdown(); self.srv.server_close()
class Weather(Server):
    def __init__(self, port, today):
        self.up = True; self.today = today; super().__init__(port)
        self.routes = [('GET', '/v1/forecast', self.forecast), ('GET', '/v1/search', lambda s, m: (200, {'results': [{'name': 'Springfield', 'admin1': 'Ontario', 'country': 'Canada', 'country_code': 'CA', 'latitude': 45.50012, 'longitude': -73.13289}]} if s.q['name'].lower().startswith('spring') else {}))]
    def forecast(self, s, m):
        if not self.up: return 502, {'error': True}
        days = [(self.today + D.timedelta(k)).isoformat() for k in range(8)]; h = [f'{d}T{k:02}:00' for d in days for k in range(24)]; return 200, {'current': {'time': h[12], 'temperature_2m': -2.4, 'apparent_temperature': -7, 'weather_code': 71, 'is_day': 0}, 'hourly': {'time': h, 'temperature_2m': [round(-6 + 5 * (1 - abs(k % 24 - 14) / 14), 1) for k in range(len(h))], 'weather_code': [[1, 71, 3, 61, 2, 0, 75, 45][k // 24] for k in range(len(h))], 'precipitation_probability': [[0, 80, 10, 65, 5, 0, 90, 0][k // 24] for k in range(len(h))], 'is_day': [int(7 < k % 24 < 17) for k in range(len(h))]}, 'daily': {'time': days, 'weather_code': [1, 71, 3, 61, 2, 0, 75, 45], 'temperature_2m_max': [-1, 0, 2, 4, 1, -3, -5, 0], 'temperature_2m_min': [-6, -5, -3, 0, -4, -9, -11, -6], 'precipitation_probability_max': [0, 80, 10, 65, 5, 0, 90, 0], 'sunrise': [f'{d}T07:50' for d in days], 'sunset': [f'{d}T16:45' for d in days]}}
class HomeAssistant(Server):
    token = 'house-token'
    def __init__(self, port):
        self.things = {k: {'entity_id': k, 'state': s, 'attributes': {'friendly_name': n, **({'unit_of_measurement': u} if u else {})}} for k, s, n, u in [('light.porch', 'off', 'Porch lights', 0), ('switch.kettle', 'on', 'Kettle', 0), ('scene.movie', '2026-01-01', 'Movie night', 0), ('lock.front_door', 'locked', 'Front door', 0), ('cover.garage', 'closed', 'Garage door', 0), ('sensor.washer_power', '3.1', 'Washer power', 'W'), ('binary_sensor.back_door', 'off', 'Back door', 0), ('fan.bathroom', 'unavailable', 'Bathroom fan', 0)]}; self.events = []; self.pressed = []; super().__init__(port); ok = lambda f: lambda s, m: f(s, m) if s.headers.get('authorization') == 'Bearer ' + self.token else (401, b'401: Unauthorized', 'text/plain')
        self.routes = [('GET', '/api/', ok(lambda s, m: (200, {'message': 'API running.'}))), ('GET', '/api/states', ok(lambda s, m: (200, list(self.things.values())))), ('GET', r'/api/states/([\w.]+)', ok(lambda s, m: (200, self.things[m[1]]) if m[1] in self.things else (404, {'message': 'Entity not found.'}))), ('POST', r'/api/services/(\w+)/(\w+)', ok(self.service)), ('POST', r'/api/events/(\w+)', ok(self.event))]
    def service(self, s, m): e = json.loads(s.body)['entity_id']; self.pressed.append((m[1], m[2], e)); t = self.things[e]; t['state'] = {'on': 'off', 'off': 'on'}.get(t['state'], t['state']); return 200, [t]
    def event(self, s, m): self.events.append((m[1], json.loads(s.body))); return 200, {'message': 'fired'}
class Immich(Server):
    """`version` picks how it behaves: 2 has photos inside albums, 3.0 needs the old search, 3.2 and later the new one."""
    key = 'immich-key'
    def __init__(self, port, version=(2, 5)):
        self.version = version; u = lambda n: f'0f8fad5b-d9cb-469f-a165-{n:012d}'; self.u = u; photo = lambda n, **k: {'id': u(n), 'type': 'IMAGE', 'localDateTime': f'20{10 + n}-07-0{n % 9 + 1}T10:00:00.000Z', 'isFavorite': False, 'isTrashed': False, 'visibility': 'timeline', 'exifInfo': {'city': 'Muskoka'}, **k}
        self.all = {n: photo(n) for n in range(1, 8)}; self.all[3]['isFavorite'] = True; self.all[4]['type'] = 'VIDEO'; self.all[7]['visibility'] = 'locked'; self.albums = {u(101): ('Cottage', [1, 2, 4]), u(102): ('Secret', [5, 6])}; self.dumb = False; super().__init__(port); ok = lambda f: lambda s, m: f(s, m) if s.headers.get('x-api-key') == self.key else (401, {'message': 'Invalid API key'})
        alb = lambda i, whole=False: {'id': i, 'albumName': self.albums[i][0], 'assetCount': len(self.albums[i][1]), 'shared': False, **({'assets': [self.all[n] for n in self.albums[i][1]]} if self.version < (3,) and whole else {'assets': []} if self.version < (3,) else {})}
        self.routes = [('GET', '/api/server/version', lambda s, m: (200, {'major': self.version[0], 'minor': self.version[1], 'patch': 0})), ('GET', '/api/albums', ok(lambda s, m: (200, [] if s.q.get('shared') else [alb(i) for i in self.albums]))), ('GET', r'/api/albums/([\w-]+)', ok(lambda s, m: (200, alb(m[1], True)) if m[1] in self.albums else (400, {'message': 'Not found or no album.read access'}))), ('POST', '/api/search/metadata', ok(self.search)), ('GET', '/api/memories', ok(lambda s, m: (200, [{'id': u(900), 'type': 'on_this_day', 'data': {'year': 2016}, 'assets': [self.all[6], self.all[7]]}]))), ('GET', r'/api/assets/([\w-]+)/thumbnail', ok(lambda s, m: (200, png(320, 200, (20, 60, 90 + int(m[1][-2:]) * 9)), 'image/png')))]
    def search(self, s, m):
        b = json.loads(s.body); new = 'filter' in b; f = b.get('filter', {}); want = f.get('albumIds', {}).get('any') if new else b.get('albumIds'); fav = f.get('isFavorite', {}).get('eq') if new else b.get('isFavorite')
        if self.dumb: want = fav = None  # a version that ignores what it doesn't know
        if self.version >= (4, 1) and not new or self.version < (3, 2) and new: return 400, {'message': 'bad shape'}
        v = [a for n, a in self.all.items() if (not want or any(n in self.albums[i][1] for i in want)) and (not fav or a['isFavorite']) and a['type'] == 'IMAGE']; at = int(b.get('cursor' if new else 'page') or 1); page, more = v[at - 1:at], at < len(v); nxt = str(at + 1) if more else None; return 200, {'albums': {}, 'assets': {'items': page, 'count': len(page), 'nextPage': None if new else nxt, 'nextCursor': nxt if new else None}}
class Google(Server):
    def __init__(self, port):
        self.at = f'http://127.0.0.1:{port}'; self.picked = False; self.ended = []; self.polls = 0; self.items = [{'id': f'p{n}', 'type': 'PHOTO', 'mediaFile': {'baseUrl': f'{self.at}/img/{n}', 'mimeType': 'image/png', 'filename': f'IMG_{n}.png'}} for n in range(3)] + [{'id': 'v', 'type': 'VIDEO', 'mediaFile': {'baseUrl': f'{self.at}/img/v'}}, {'id': 'evil', 'type': 'PHOTO', 'mediaFile': {'baseUrl': 'http://127.0.0.1:1/steal', 'filename': 'x'}}]; super().__init__(port); ok = lambda f: lambda s, m: f(s, m) if s.headers.get('authorization') == 'Bearer yes' else (401, {'error': {'status': 'UNAUTHENTICATED'}})
        self.routes = [('POST', '/token', self.token), ('POST', '/sessions', ok(lambda s, m: (200, {'id': 's1', 'pickerUri': f'{self.at}/picker/s1', 'pollingConfig': {'pollInterval': '0.3s', 'timeoutIn': '1800s'}, 'mediaItemsSet': False}))), ('GET', '/sessions/s1', ok(self.poll)), ('DELETE', '/sessions/s1', ok(lambda s, m: (self.ended.append(1), (200, {}))[1])), ('GET', '/items', ok(lambda s, m: (200, {'mediaItems': self.items[2:]} if s.q.get('pageToken') else {'mediaItems': self.items[:2], 'nextPageToken': 'more'}))), ('GET', r'/img/(\w+)=w2560-h2560', ok(lambda s, m: (200, png(300, 200 + int(m[1]) * 10), 'image/png')))]
    def token(self, s, m): f = dict(urllib.parse.parse_qsl(s.body.decode())); self.form = f; return (200, {'access_token': 'yes', 'expires_in': 3599}) if f.get('code') == 'good' and f.get('client_secret') == 'shh' else (400, {'error': 'invalid_grant'})
    def poll(self, s, m): self.polls += 1; return 200, {'id': 's1', 'mediaItemsSet': self.picked, 'pollingConfig': {'pollInterval': '0.3s', 'timeoutIn': '900s'}}
class Cooking(Server):
    def __init__(self, port):
        super().__init__(port); r = {'@context': 'https://schema.org', '@type': 'Recipe', 'name': 'Friday tacos', 'recipeYield': '4 servings', 'totalTime': 'PT35M', 'image': [f'http://127.0.0.1:{port}/tacos.png'], 'recipeIngredient': ['500 g minced beef', '2 onions, chopped', '1 (14 oz) can black beans', '8 taco shells', 'Salt to taste', '&frac12; cup grated cheese'], 'recipeInstructions': [{'@type': 'HowToStep', 'text': 'Fry the onions for 5 minutes, then the beef for 10 minutes.'}, {'@type': 'HowToStep', 'text': 'Add the beans and simmer for 15 to 20 minutes.'}, {'@type': 'HowToStep', 'text': 'Fill the shells and add cheese.'}]}
        self.routes = [('GET', '/tacos', lambda s, m: (200, f'<html><head><title>x</title><script type="application/ld+json">{json.dumps(r)}</script></head><body>hi</body></html>'.encode())), ('GET', '/tacos.png', lambda s, m: (200, png(900, 600, (160, 60, 20), (250, 210, 90)), 'image/png')), ('GET', '/plain', lambda s, m: (200, b'<html><p>No recipe here')), ('GET', '/shut', lambda s, m: (403, b'no')), ('GET', '/big', lambda s, m: (200, b'<p>' + b'x' * (9 << 20)))]
