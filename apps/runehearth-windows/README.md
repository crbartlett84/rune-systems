# RuneHearth for Windows

Your home on the desktop: what's due today, the boards, chat and timers. It needs a [RuneHearth](../runehearth/README.md)
server, version 0.2.0 or newer. There's nothing to install: run `RuneHearth.exe` and sign in with the same name and
password as in the browser.

- **Where it is** can be an address like `home.example.com` or `192.168.1.20:8430`. A public address is always reached
  over https, unless you type `http://` yourself. It trusts the certificates Windows trusts, your own included.
- **Closing the window** leaves it by the clock, so notifications keep coming. Quit from the icon there.
- **Ctrl+Alt+H** adds something from anywhere. In the window: Ctrl+1 to 4 for the pages, Ctrl+N to add, Ctrl+F to
  search, Esc to close what's open.
- Meals, calendars, people, making boards, repeats and links are in the browser. The app has buttons that take you there.

**What it leaves on the PC.** Settings are in `%APPDATA%\Rune Systems\RuneHearth`. The sign-in there is locked to your
Windows account, and your password is never kept. While notifications are on, it adds itself to your Start menu, because
Windows only shows notifications from programs there. Files you save from chat go to Downloads.

Sign out in Settings ends the sign-in on the server too. You can also end it from Settings in the browser.

Free and open source under the GPL v3.
