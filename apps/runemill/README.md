# RuneMill

Drop videos in one folder, get them out of another, converted the way you chose. It runs in Docker and you use it
from a web page, on a computer or a phone.

- **Watched folders.** Each has its own output folder and preset. Folders inside are kept. A file starts once it
  has stopped changing, so half-copied downloads are left alone.
- **Presets.** Car stereo, Phones and tablets, TV from a USB stick, Save space, and Just tidy the tracks are built
  in. Start from one or make your own: size, format, languages and their order, commentary, subtitles, loudness.
- **Says what it will do**, in plain words, and can make 20 seconds of a video so you can see and hear it first.
- **Checks every result.** If it's too short, missing a track or doesn't play to the end, it's thrown away.
- **Leaves originals alone**, unless you tell a folder to delete them once their result has been checked.
- **Uses your graphics card** if there is one it can use, and the processor if not.

## Start it

Open [compose.yaml](compose.yaml), put in your two folders, then from this folder:

```sh
docker compose up -d
```

The first time it builds itself, which takes about five minutes. Then open `http://your-server:8420`.

Or without compose, from the top of the repository:

```sh
docker build -f apps/runemill/Dockerfile -t runemill .
docker run -d --name runemill -p 8420:8420 -e PUID=1000 -e PGID=1000 \
  -v ./config:/config -v /path/to/videos:/input -v /path/to/results:/output runemill
```

| Setting | What it does | Unless you set it |
|---|---|---|
| `PUID`, `PGID` | Who new files belong to | root |
| `UMASK` | Permissions of new files, such as `002` | the container's |
| `TZ` | Time zone, for working hours | UTC |
| `RUNEMILL_PASSWORD` | Asks for this password | no password |
| `RUNEMILL_FOLDERS` | Folders it may use, split by `:` | `/input`, `/output`, `/media` and `/data`, if they're there |
| `PORT` | Port it listens on | 8420 |

**Reaching it from outside.** Set a password and put it behind a reverse proxy that does HTTPS. It works at the
top of a domain or under a path such as `/runemill/`.

**Graphics cards.** For Intel and AMD add `--device /dev/dri`. For NVIDIA install the NVIDIA Container Toolkit and
add `--gpus all`. Settings shows what it found.

## Without the page

Many seedboxes can't run Docker. The same program converts from a command line, if ffmpeg is installed:

```sh
runemill convert car ~/downloads/shows ~/for-the-car
```

It goes through every folder, skips what's already done, and says what it did.

## Test it

```sh
cargo test -p runemill --lib
cargo build -p runemill && python3 apps/runemill/tests/mill.py target/debug/runemill
```
