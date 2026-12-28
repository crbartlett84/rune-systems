# Rune Systems

Small, fast Windows tools with one look. Free and open source (GPL v3).

| | |
|---|---|
| `apps/runeflow` | **RuneFlow**: which program owns every connection and listening port on this PC |
| `apps/runetrail` | **RuneTrail**: any log, or several on one timeline |
| `crates/rune-ui` | The shared look. Read [DESIGN.md](DESIGN.md) before changing it |
| `crates/rune-win` | Shared Windows facts: processes, services, signatures, icons, elevation |

A new app is a new folder in `apps` that depends on both crates.

## RuneFlow

- **Processes**: pick one to see its ports and flows branch off it, what launched it, who signed it and which services it runs.
- **Flows**: every TCP connection, which way it started, and a name for the other end.
- **Ports**: everything listening, and whether it can be reached beyond this PC.
- **History**: what has closed since RuneFlow opened. Kept in memory only.

Search takes plain words, or `pid:1234`, `port:443`, `ip:10.0.`. Keys: Ctrl+1 to 4 for the views,
Ctrl+F search, Ctrl+P pause, Ctrl+S save, Esc closes details.

Administrator rights are optional. They add bytes sent and received per flow, details of Windows'
own processes, and closing a connection.

**What it sends:** address lookups to this PC's own DNS server (turn them off with "Names on"), and
a WHOIS request to the address registries when you press "Who owns this address". Nothing else.

**What it can't see:** a connection that opens and closes within a quarter of a second, and byte
counts for UDP. Windows doesn't offer those without a driver or an event trace.

`runeflow-cli [-a] [-c] [-n] [name or PID]` prints the same facts for scripts, with tcpvcon's switches.

## RuneTrail

Open one log to read it. Open several to see them on one timeline, each branching off in its own colour.

- **Reads**: CMTrace and OneTrace logs, Windows servicing, DISM, setup and driver logs, JSON lines, CSV, syslog, web server
  and IIS logs, and any text with times in it. It works out which by itself. UTF-8 and UTF-16.
- **Big files**: only an index is kept in memory, about 17 bytes per entry. The file itself stays on disk.
- **Live**: new lines appear as they're written. Follow keeps the newest in view.
- **Finds**: plain words or regex, only errors, or every line with F3 stepping through the matches.
- **Explains**: an error code in an entry is shown with what Windows says it means.

Keys: Ctrl+O open, Ctrl+Shift+O open a folder (its 30 newest logs), Ctrl+F search, F3 and Shift+F3 next and previous,
Ctrl+T timeline, Ctrl+Tab next log, Ctrl+W close, End follow, Ctrl+C copy.

It only reads. It never changes a log, keeps one locked, or sends anything anywhere.

Not yet: Windows event logs (.evtx) and traces (.etl).

A log that doesn't state its time zone is taken as this PC's time. Its "Clock" button switches it to UTC.

## Building

On Windows with Rust (MSVC) and the Windows SDK: `cargo build --release`.

From Linux: install `gcc-mingw-w64-x86-64-posix` and the `x86_64-pc-windows-gnu` target, run
`tools/compile-shaders.ps1` once on a Windows PC, then
`GPUI_SHADERS_DIR=/path/to/cso cargo build --release --target x86_64-pc-windows-gnu`.

Tests: `cargo test -p runeflow --lib` and `cargo test -p runetrail --lib`.
