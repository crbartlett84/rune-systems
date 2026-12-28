# Rune Systems

Small, fast Windows tools with one look. Free and open source (GPL v3).

| | |
|---|---|
| `apps/runeflow` | **RuneFlow**: which program owns every connection and listening port on this PC |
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

## Building

On Windows with Rust (MSVC) and the Windows SDK: `cargo build --release`.

From Linux: install `gcc-mingw-w64-x86-64-posix` and the `x86_64-pc-windows-gnu` target, run
`tools/compile-shaders.ps1` once on a Windows PC, then
`GPUI_SHADERS_DIR=/path/to/cso cargo build --release --target x86_64-pc-windows-gnu`.

Tests: `cargo test -p runeflow --lib`.
