# RuneHearth API, version 1

The web page uses exactly this, and nothing else. Everything is JSON under `/api/v1/`.

**Signing in.** `POST /sign-in` with `name`, `password` and `device` gives a `token`. Send it on every request as
`Authorization: Bearer TOKEN`. For your own scripts, make a key in Settings instead. If you use the page's cookie, send
the header `x-rune: 1` on anything that isn't a `GET`.

**When something is wrong** you get a 4xx status and `{"error": "words you can show"}`. 401 means sign in again.

```sh
curl -H "Authorization: Bearer $KEY" https://home.example.com/api/v1/home
curl -H "Authorization: Bearer $KEY" -H "Content-Type: application/json" \
  -d '{"name":"Milk"}' https://home.example.com/api/v1/boards/4/items
```

| | | |
|---|---|---|
| `GET` | `/start` | The app, its version, and whether it's `new` (nobody has an account). No sign-in needed |
| `POST` | `/start` | Makes the first account: `name`, `password`, `device`. Works once |
| `POST` | `/sign-in`, `/sign-out` | |
| `GET` | `/me` | You, everyone else, the boards you can see with counts, unread messages, timers, settings, and today's date at home |
| `GET` | `/home` | What's due from every board, up to five weeks ahead, events and meals this week, dates to know, and what got done |
| `GET` | `/count` | A few numbers for a dashboard: `late`, `today`, `events`, `dinner`, and the same for each person |
| `GET` | `/agenda?from=&to=` | Things due and calendar events between two days |
| `GET` `POST` | `/calendars` | Calendars from elsewhere: `name`, `url`, `color`, `share` (`everyone`, `adults` or `me`). `PATCH` `/calendars/{id}` changes one, `/calendars/{id}/remove` ends it |
| `GET` | `/search?q=` | Things on any board you can see |
| `POST` | `/boards` | `starter` (see `/me`) and `name`, or a whole board of your own |
| `GET` `PATCH` | `/boards/{id}` | The board and everything on it. Change `name`, `about`, `color`, `share`, `columns`, `groups`, `rules`, `pos`, `archived` |
| `POST` | `/boards/{id}/items` | `name`, and if you like `group`, `vals`, `steps`, `repeat` |
| `GET` | `/boards/{id}/log`, `/boards/{id}/bin` | What happened, and what was thrown away |
| `POST` | `/boards/{id}/tidy` | Puts finished things in the bin |
| `POST` | `/boards/{id}/remove` | For good. The board must be `archived` first |
| `GET` | `/items/{id}` | One thing with its comments, files, what it's linked to, history and when it was done |
| `PATCH` | `/items/{id}` | Send only what changes: `done`, `name`, `group`, `board`, `after`, `vals`, `steps`, `repeat`. Gives back `item`, `undo`, and `next` if it comes round again |
| `POST` | `/items/{id}/remove`, `/restore`, `/comments` | |
| `POST` | `/items/{id}/links` | `to`: another thing it goes with. `on: false` unlinks them |
| `POST` | `/undo/{id}` | Puts one change back, if nothing has changed since |
| `GET` `POST` | `/chats` | Yours, and starting one: `people`, and `name` for a group |
| `GET` `POST` | `/chats/{id}` | The newest 60 messages (`?before=ID` for earlier), and saying something: `text`, `item`, `files` (ids of files you've just sent) |
| `POST` | `/chats/{id}/read` | `to`: the last message you've seen |
| `POST` | `/messages/{id}/remove` | Takes back your own |
| `POST` `PATCH` | `/people`, `/people/{id}` | Adding and changing people |
| `GET` `POST` | `/sessions` | Where you're signed in, and making a key. `/sessions/{id}/remove` ends one |
| `GET` `POST` | `/push` | The server's public key, and a browser's push subscription as it comes. `/push/remove` with `endpoint` |
| `POST` | `/calendar` | A new calendar address. The old one stops |
| `POST` | `/files?name=` | The file itself as the body, not JSON. `&item=ID` puts it on a thing, `&frame` on the photo frame. Gives its `id` |
| `GET` | `/files/{id}`, `/files/{id}/small` | The file, whole or a `Range` of it, and a small JPEG if it's a picture (`width` is set). `/remove` and `/restore` for ones on things |
| `GET` `POST` | `/meals?from=&to=` | The plan. Adding: `day`, `slot` (`breakfast`, `lunch`, `dinner`), `recipe` or `name`, `cook`, `serves`. `PATCH` `/meals/{id}`, `/meals/{id}/remove` |
| `GET` | `/meals/needs?from=&to=` | Everything those meals need, added up, and which of it you have or have listed |
| `POST` | `/meals/shop` | `board`, and `things` with `name` and `many` |
| `GET` `POST` | `/recipes` | `name`, `serves`, `minutes`, `ingredients` (a list of lines), `method`, `link`, `photo`. `GET` `/recipes/{id}?serves=6` gives the lines for six as `shown` |
| `POST` | `/recipes/read` | `url`: reads the recipe on that page. Nothing is kept until you add it |
| `GET` `POST` | `/headsups` | `calendar` or null for any, `words`, `name`, `board`, `group`, `who`, `lead` (days before, or null for before that month starts). `/headsups/preview?words=&calendar=` tries one |
| `GET` `POST` | `/timers` | `name`, `secs`. The answer has `now`, what time it is at home, because devices' clocks differ |
| `POST` | `/timers/{id}` | `do`: `pause`, `go`, `stop`, or `add` with `secs` |
| `GET` `POST` | `/weather` | The forecast at home, by hour and day, or null if no place is set. `/weather/places?q=` finds one |
| `GET` | `/house` | Home Assistant's buttons and how things are. `POST` `/house/press` with `id` presses one |
| `GET` `POST` | `/house/watches` | To-dos that appear when something happens: `entity`, `how` (`becomes`, `below`, `above`), `value`, `mins`, `name`, `board`, `group`, `who` |
| `GET` `PATCH` | `/frame` | The photo frame's settings. `/frame/photos` is what it shows: each `src` is another address here |
| `POST` | `/screen` | Turns whatever is signed in with this token into a shared screen, for good. `/screens` lists them |
| `PATCH` | `/settings` | `slots` (meals you plan), `always` (what's always in the cupboard), `kitchen` |
| `GET` | `/live` | See below |

## Things

```json
{ "id": 12, "board": 3, "group": "g1", "name": "Vacuum", "done": false, "rev": 4,
  "vals": { "who": [2], "due": "2027-01-04T18:00", "status": "s1", "a1b2c3d4": 25.5 },
  "steps": [{ "id": "9f", "text": "Upstairs", "done": true }],
  "repeat": { "every": 2, "unit": "week", "days": [1, 4], "from_done": false, "turns": [2, 5] } }
```

`vals` holds the board's own columns by id. When you change it, send only the ones that changed, and `null` to clear
one. Every board uses the same id for the columns that matter elsewhere: `who`, `due` and `status`.

| Kind of column | Its value |
|---|---|
| `status`, `choice` | The id of one of its `options`. A status option with `done` finishes the thing |
| `people` | A list of ids |
| `date` | `2027-01-04`, or `2027-01-04T18:00` in the home's own time |
| `text`, `link` | Text |
| `number`, `money` | A number |
| `check` | `true` or `false` |

`after` puts something after another on the board, or first if it's `null`. `repeat.days` are Monday 1 to Sunday 7.

A date column can have `remind`, a number of days. Then its dates are in `dates` on `/home` from that many days before.

## Shared screens

A session turned into a shared screen has no person: `/me` says `id` 0 and `role` `screen`. It sees only boards that are
for everyone. It can finish things and tick steps, with `as` saying whose id it was: `{"done": true, "as": 3}`, and the
same on `/undo/{id}`. It can add to a board with a `name` and `group`, use timers and press the house buttons.

## Hearing about changes

`GET /live` stays open and sends server-sent events: `change` with `{"board": 3, "item": 12}`, `chat` with
`{"chat": 1}`, and `timers`. These only say where something changed, so fetch it again. Board 0 means anything else:
people, meals, settings or the list of boards. Fetch everything again whenever you reconnect.

`note` is a notification for whoever is connected, the same as the ones browsers get: `{"title": "Ann in Home", "text":
"Dinner is ready", "to": "chat-1", "tag": "chat-1"}`. A newer one with the same `tag` replaces the old. `to` says where
it belongs: `chat-ID`, `item-ID` or `today`.
