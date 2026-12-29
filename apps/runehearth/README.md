# RuneHearth

A place to run a home from: boards for chores, upkeep, projects, shopping, bills and trips, one page that shows
what's due today, meals, a family chat, and a screen for the kitchen wall. You keep it on your own server and everyone
signs in from a browser or a phone.

- **Boards** with your own groups and columns, seen as a table, cards, photos or a calendar. Drag things around, set
  rules such as "when it's finished, move it to Finished", and undo.
- **Chores that come round by themselves**, take turns between people, and remember who did them last.
- **Today**: everything due from every board, for everyone or just you, with dinner, the calendar and the weather.
- **Photos and files** on anything on a board, and in chat.
- **A house file**: each appliance's manual, receipt, filter size and warranty, linked to the jobs that go with it. It
  says so a month before a warranty ends.
- **Meals**: plan the week, keep recipes (paste a link and it reads them), and put what you need on the shopping list,
  added up across recipes and without what you always have. Times in a recipe start a timer.
- **A kitchen screen**: any tablet or old computer becomes a shared screen. Tap your face to finish something, start a
  timer, add to a list, press a light. When nobody is using it, it's a photo frame, and at night it dims.
- **Chat**: one everybody shares, and private ones only the people in them can read. You can talk about something on
  a board and it links to it.
- **Notifications** on phones and computers: messages, things people give you, a reminder when yours are due, and
  timers you started.
- **People**: whoever runs the home, grown-ups, and children, who can finish things and chat but not change boards.
  A board can be for everyone, grown-ups only, or certain people.
- **Calendars, both ways**: bring in Google, Outlook, iCloud, school or sports calendars by their address, and get an
  address that puts what's due at home into your own calendar. **Heads-ups** turn an event into a job beforehand: a
  school day off can become "Tell daycare".
- **An API** for everything, which the page itself uses. See [API.md](API.md).

## Start it

Set your time zone in [compose.yaml](compose.yaml), then from this folder:

```sh
docker compose up -d
```

The first time it builds itself, which takes up to ten minutes. Open `http://your-server:8430` and set up your
account straight away: until the first person has, anyone who can open the page could.

| Setting | What it does | Unless you set it |
|---|---|---|
| `TZ` | Time zone. Decides when today starts and when reminders come | UTC |
| `PUID`, `PGID` | Who the files belong to | root |
| `PORT` | Port it listens on | 8430 |
| `RUNEHEARTH_FILE_MB` | The biggest photo or file someone can add, in MB | 200 |
| `RUNEHEARTH_PUSH_HOSTS` | More push services to allow, such as your own, split by `,` | the ones browsers use |
| `HOME_ASSISTANT_URL`, `HOME_ASSISTANT_TOKEN` | Links Home Assistant from here instead of in Settings | set in Settings |
| `IMMICH_URL`, `IMMICH_API_KEY` | The same for Immich | set in Settings |
| `RUNEHEARTH_WEATHER`, `RUNEHEARTH_PLACES` | Your own Open-Meteo server, if you run one | Open-Meteo's |

**Behind your own proxy**, let it pass big uploads. Nginx stops them at 1 MB unless you set `client_max_body_size 200m;`.

## Notifications need https

Browsers only allow notifications on pages opened over https. Any of these will do:

- **Tailscale**: `tailscale serve --bg 8430` gives you an https address only your own devices can open.
- **A reverse proxy** you already have, such as Caddy, Traefik or Nginx Proxy Manager. For Caddy, the whole setup is
  `home.example.com { reverse_proxy localhost:8430 }`. A path such as `/hearth/` works too.
- **Cloudflare Tunnel**, pointed at `http://localhost:8430`.

Then open Settings in RuneHearth on each device and turn them on. **On an iPhone or iPad**, add the page to the Home
Screen first (Share, then Add to Home Screen) and open it from there. It needs iOS 16.4 or later.

What a notification says is locked so that only the device can read it. Google, Apple, Mozilla or Microsoft carry it
without seeing inside.

## The kitchen screen

On the tablet, open RuneHearth, sign in, go to Settings and press **Make this device one** under Kitchen screen. That
signs you out on it for good. From then on it's nobody's: it can finish things, start timers, add to lists and press the
house buttons, and it can't open chats, private boards or settings. Remove it any time from your own Settings.

- **Over https** it keeps itself awake. Over plain http, set the tablet to never sleep.
- **On an old Windows tablet or computer**, this opens it with nothing else on the screen:
  `msedge --start-fullscreen --app=https://home.example.com`. Put it in the Startup folder. Edge's own kiosk mode forgets
  the sign-in each time.
- **The first timer needs one tap** on the screen after it starts, because browsers stay silent until someone touches them.

## Photos for the frame

Set these up in Settings, under Photo frame. Use any or all of them.

- **Your own pictures**, added there. A copy big enough for a screen is kept.
- **Immich** (tested against how versions 2 to 4 answer): its address and an API key that allows `album.read`,
  `asset.read`, `asset.view` and `memory.read`. The frame can show albums, favourites, and this day in other years. New
  photos turn up within a quarter of an hour. Only what you chose can be reached through RuneHearth.
- **Google Photos**: since 2025 Google only shows an app the photos you hand it, so you pick them there and RuneHearth
  keeps its own copies. New photos in an album don't follow by themselves; pick again. It needs https, and each home makes
  its own free key at Google. Settings walks you through it.

## Home Assistant

Link it in Settings with its address and a long-lived access token.

- **Buttons** on the kitchen screen for lights, switches, fans, scenes, scripts and buttons. Only the ones you choose
  can be pressed. Locks, doors, valves and alarms can't be buttons.
- **To-dos when something happens**: when the washer's power goes below 5 W for two minutes, add "Move the laundry". It
  looks every 15 seconds, so choose something that stays the way it ends up.
- **The other way**, Home Assistant hears two events you can start automations from, `runehearth_finished` and
  `runehearth_added`, with the `name`, `board` and `person`. Only for boards everyone at home can see. The token has to
  belong to an administrator for this part.
- **Numbers for a dashboard** come from `/api/v1/count`:

```yaml
rest:
  - resource: https://home.example.com/api/v1/count
    headers: { Authorization: !secret runehearth_key }   # "Bearer " and a key from Settings
    sensor:
      - { name: Jobs today, value_template: "{{ value_json.today }}" }
      - { name: Dinner, value_template: "{{ value_json.dinner }}" }
```

## What leaves your home

Nothing, unless you turn it on. The weather service gets a spot rounded to about a kilometre, and nothing else. A recipe
link is fetched from its site once. Calendars are fetched from the addresses you give. Notifications go through the
browser's own service, locked. Weather is by [Open-Meteo](https://open-meteo.com/), free for homes, under CC BY 4.0.

## Looking after it

Everything is in the `data` folder. **Back up the whole folder.** A copy of the boards, chats and recipes is made every
day in `data/copies` and two weeks are kept, but photos and files are only in `data/files`. To go back to a copy, stop
RuneHearth, delete `runehearth.db-wal` and `runehearth.db-shm` if they're there, put the copy in place of
`runehearth.db`, and start it again.

Something thrown away or taken off keeps its photos for a month, then they're cleared.

Someone locked out: `docker exec runehearth runehearth password "Their name" "a new password"`

## Test it

```sh
cargo test -p runehearth --lib
pip install cryptography && cargo build -p runehearth
python3 apps/runehearth/tests/home.py target/debug/runehearth
python3 apps/runehearth/tests/more.py target/debug/runehearth
```

The second one brings its own pretend Home Assistant, Immich, Google, weather and cooking site.
