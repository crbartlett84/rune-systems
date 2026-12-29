# RuneHearth

A place to run a home from: boards for chores, upkeep, projects, shopping, bills and trips, one page that shows
what's due today, and a family chat. You keep it on your own server and everyone signs in from a browser or a phone.

- **Boards** with your own groups and columns, seen as a table, cards or a calendar. Drag things around, set rules
  such as "when it's finished, move it to Finished", and undo.
- **Chores that come round by themselves**, take turns between people, and remember who did them last.
- **Today**: everything due from every board, for everyone or just you.
- **Chat**: one everybody shares, and private ones only the people in them can read. You can talk about something on
  a board and it links to it.
- **Notifications** on phones and computers: messages, things people give you, and a reminder when yours are due.
- **People**: whoever runs the home, grown-ups, and children, who can finish things and chat but not change boards.
  A board can be for everyone, grown-ups only, or certain people.
- **Calendars, both ways**: bring in Google, Outlook, iCloud, school or sports calendars by their address and see them
  beside what's due, and get an address that puts what's due at home into your own calendar.
- **An API** for everything, which the page itself uses. See [API.md](API.md).

## Start it

Set your time zone in [compose.yaml](compose.yaml), then from this folder:

```sh
docker compose up -d
```

The first time it builds itself, which takes about five minutes. Open `http://your-server:8430` and set up your
account straight away: until the first person has, anyone who can open the page could.

| Setting | What it does | Unless you set it |
|---|---|---|
| `TZ` | Time zone. Decides when today starts and when reminders come | UTC |
| `PUID`, `PGID` | Who the files belong to | root |
| `PORT` | Port it listens on | 8430 |
| `RUNEHEARTH_PUSH_HOSTS` | More push services to allow, such as your own, split by `,` | the ones browsers use |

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

## Looking after it

Everything is in the `data` folder. A copy is made every day in `data/copies` and two weeks are kept. To go back to
one, stop RuneHearth, delete `runehearth.db-wal` and `runehearth.db-shm` if they're there, put the copy in place of
`runehearth.db`, and start it again.

Someone locked out: `docker exec runehearth runehearth password "Their name" "a new password"`

## Test it

```sh
cargo test -p runehearth --lib
pip install cryptography && cargo build -p runehearth && python3 apps/runehearth/tests/home.py target/debug/runehearth
```
