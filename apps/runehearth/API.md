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
| `GET` | `/me` | You, everyone else, the boards you can see with counts, unread messages, and today's date at home |
| `GET` | `/home` | What's due from every board, up to five weeks ahead, and what got done this week |
| `GET` | `/agenda?from=&to=` | Things due and calendar events between two days |
| `GET` `POST` | `/calendars` | Calendars from elsewhere: `name`, `url`, `color`, `share` (`everyone`, `adults` or `me`). `PATCH` `/calendars/{id}` changes one, `/calendars/{id}/remove` ends it |
| `GET` | `/search?q=` | Things on any board you can see |
| `POST` | `/boards` | `starter` (see `/me`) and `name`, or a whole board of your own |
| `GET` `PATCH` | `/boards/{id}` | The board and everything on it. Change `name`, `about`, `color`, `share`, `columns`, `groups`, `rules`, `pos`, `archived` |
| `POST` | `/boards/{id}/items` | `name`, and if you like `group`, `vals`, `steps`, `repeat` |
| `GET` | `/boards/{id}/log`, `/boards/{id}/bin` | What happened, and what was thrown away |
| `POST` | `/boards/{id}/tidy` | Puts finished things in the bin |
| `POST` | `/boards/{id}/remove` | For good. The board must be `archived` first |
| `GET` | `/items/{id}` | One thing with its comments, history and when it was done |
| `PATCH` | `/items/{id}` | Send only what changes: `done`, `name`, `group`, `board`, `after`, `vals`, `steps`, `repeat`. Gives back `item`, `undo`, and `next` if it comes round again |
| `POST` | `/items/{id}/remove`, `/restore`, `/comments` | |
| `POST` | `/undo/{id}` | Puts one change back, if nothing has changed since |
| `GET` `POST` | `/chats` | Yours, and starting one: `people`, and `name` for a group |
| `GET` `POST` | `/chats/{id}` | The newest 60 messages (`?before=ID` for earlier), and saying something: `text`, `item` |
| `POST` | `/chats/{id}/read` | `to`: the last message you've seen |
| `POST` | `/messages/{id}/remove` | Takes back your own |
| `POST` `PATCH` | `/people`, `/people/{id}` | Adding and changing people |
| `GET` `POST` | `/sessions` | Where you're signed in, and making a key. `/sessions/{id}/remove` ends one |
| `GET` `POST` | `/push` | The server's public key, and a browser's push subscription as it comes. `/push/remove` with `endpoint` |
| `POST` | `/calendar` | A new calendar address. The old one stops |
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

## Hearing about changes

`GET /live` stays open and sends server-sent events: `change` with `{"board": 3, "item": 12}` and `chat` with
`{"chat": 1}`. They only say where something changed, so fetch it again. Board 0 means people or the list of boards.
Fetch everything again whenever you reconnect.
