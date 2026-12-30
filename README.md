# Rune Systems

Small, fast Windows tools with one look. Free and open source (GPL v3).

| | |
|---|---|
| `apps/runeflow` | **RuneFlow**: which program owns every connection and listening port on this PC |
| `apps/runetrail` | **RuneTrail**: any log, or several on one timeline |
| `apps/runevault` | **RuneVault**: certificates, keys and keystores, soonest to expire first |
| `apps/runepulse` | **RunePulse**: what your PC is doing, what it was doing, and who's behind it |
| `apps/runemill` | **RuneMill**: watches folders and converts videos the way you choose, in Docker with a web page ([readme](apps/runemill/README.md)) |
| `apps/runehearth` | **RuneHearth**: boards, chores, meals, chat and a kitchen screen for a home, in Docker with a web page and an API ([readme](apps/runehearth/README.md)) |
| `apps/runehearth-windows` | **RuneHearth for Windows**: the same home on the desktop, with notifications and an icon by the clock ([readme](apps/runehearth-windows/README.md)) |
| `apps/runecloud` | **RuneCloud**: what's in Azure, what you can't see there, who has access and what looks like too much, which security problems to fix first, a map of your networks and what can reach what, what it costs, what's drifted from Terraform, what a Terraform plan would really do, your own AI model to ask about it or turn a task into a draft pull request, a way to run a change you've read and approved, and reports for the people who need to know ([readme](apps/runecloud/README.md)) |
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

## RuneVault

Open files, whole folders and Windows' own certificate stores together, and see what expires next.

- **Opens**: PEM, DER, PFX/P12 (old and new protection), JKS, JCEKS, P7B, signing requests, and keys as PKCS#8, PKCS#1 or SEC1,
  with a password or without. The contents decide what a file is, never its name.
- **Saves**: any of those certificates as PEM, DER, P7B, PFX or JKS, with the chain above them. That is also how to convert.
- **Creates**: RSA, EC and Ed25519 keys with a certificate, a signing request or a CA, and signs requests with a CA you have open.
- **Joins up**: a key in one file finds its certificate in another, even one your CA sends back a week later.
- **Checks**: whether Windows trusts it and, when you ask, whether it's been revoked.

Keys: Ctrl+O open, Ctrl+Shift+O folder, Ctrl+N create, Ctrl+S save as, Ctrl+click to pick several, Ctrl+F search, Ctrl+W close.

**Private keys** are never shown. Saving one needs a password unless you say otherwise. RuneVault wipes its own copies of a key
from memory when you close the file. Copies made on the way by the libraries and text boxes it uses may linger until it exits.

**What it sends:** nothing, until you press "Check online". Windows then contacts the certificate's issuer.

It never changes the Windows stores. Not yet: importing into them, revocation lists, OpenSSH keys, smart cards and other hardware keys.

## RunePulse

A task manager that remembers. It records every second while it's open, so you can click a spike and see what caused it.

- **Programs**: by name, as a tree of who started what, or one by one. Processor, memory, reads and writes, graphics.
- **Rewind**: click or drag the timeline, or use the left and right arrows. The whole list goes back to that second. Up to an hour, in memory only.
- **One line that says how it's going**, and who's behind it.
- **Climbing memory** is flagged after ten minutes of only going up (it needs at least five).
- **Each program**: who signed it, what started it, its command line, services and loaded files. Suspend it, change its priority, use
  efficiency mode, or end it with everything it started.
- **Counters**: Performance Monitor's numbers, in sets that answer a question and say what's bad. Or watch any counter and save it as CSV.
- **Services and Startup**: start, stop, turn on, turn off. The startup switches are the same ones Task Manager uses.
- **In use?**: pick or drop a file to see who has it open.

Keys: Ctrl+1 to 5 for the pages, Ctrl+F search, Left and Right to step through time, Ctrl+N back to now, Delete to end a program.

**What the numbers mean.** Processor is the share of the whole PC's time, so it can differ from Task Manager, which counts extra speed.
Memory is what a program has to itself. Reads and writes include files, network and pipes, because Windows only separates those for
administrators. Graphics is the busiest engine.

It sends nothing. Administrator rights are only needed to change Windows' own programs and services.
Not yet: network use per program, users, history after it closes, and replacing Task Manager on Ctrl+Shift+Esc.

## Building

On Windows with Rust (MSVC) and the Windows SDK: `cargo build --release`.

From Linux: install `gcc-mingw-w64-x86-64-posix` and the `x86_64-pc-windows-gnu` target, run
`tools/compile-shaders.ps1` once on a Windows PC, then
`GPUI_SHADERS_DIR=/path/to/cso cargo build --release --target x86_64-pc-windows-gnu`.

Tests: `cargo test -p runeflow --lib`, `cargo test -p runetrail --lib`, `cargo test -p runepulse --lib` and `cargo test -p runevault`. RuneVault's compare every
format with OpenSSL and Java's keytool, both ways, and need both installed.
