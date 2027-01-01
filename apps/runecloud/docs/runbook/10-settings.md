# 10. Settings and care

[Runbook](README.md) | Before: [9. Telling people](9-reports.md) | Next: [11. When something's wrong](11-trouble.md)

![Settings: your rules, the model, what RuneCloud may do, and what it keeps](../settings.webp)

## Set your own rules

Your rules say which ports, regions, address ranges and names a plan has to stick to.

1. **Settings**, **Start a new one**. Save `rules.json` somewhere your team can read.
2. Change it in any editor. [The readme](../../README.md#your-rules) has an example with everything in it. All of it is optional.
3. **Choose a rules file** to use it. A `rules.json` beside `RuneCloud.exe` is picked up by itself.
4. Open a plan to check that it does what you meant.

Keep the file in your own repo. It describes your company, so it doesn't belong anywhere public.

## Use the terminal

![The terminal along the bottom, with a command waiting on its prompt](../terminal.webp)

1. **Settings**, **Have a terminal in RuneCloud**. Ctrl+` opens and hides it.
2. Look at the right end of its bar. That's the subscription you're on. **Red means production.** **Switch** changes it, for everything on this PC that uses the Azure CLI.

What you run there can change Azure. RuneCloud never presses Enter for you.

## See what RuneCloud did

![The audit log: what was done, when, by whom, and how it ended](../audit.webp)

1. Ctrl+L, or **Settings**, **Logs**, **Look**.
2. **Audit** is what was done. The line at the top says whether anyone changed it since.
3. **Diagnostic** has every question to Azure, with the request ID that Microsoft's support asks for. It's kept 30 days.
4. **Copy with names hidden** before you send either to someone outside.

## Lock it down for a company

An administrator can set these under `HKLM\Software\Policies\Rune Systems\RuneCloud`, as DWORD values of 1. They only make RuneCloud stricter.

| Value | What it does |
|---|---|
| `ReadOnly` | Nothing can be proposed or run |
| `SecondPerson` | Someone else has to have approved the pull request |
| `NoUpdateCheck` | It doesn't ask GitHub whether there's a newer version |

What an account can do in Azure is still up to its roles there.

## Get a newer version

Home says when there is one. Unpack it over the old one, or next to it. Your settings stay, because they aren't in that folder.

## Move to another PC, or start over

- Settings are in `%APPDATA%\Rune Systems\RuneCloud`, locked to your Windows account. They can't be opened on another PC, so set it up again there. Your `rules.json` can go along.
- **Settings**, **Delete the inventory and snapshots** clears what was read from Azure, and keeps your notes.

## Remove it

1. Turn off **Start with Windows** under **Watch**, if it's on.
2. **Forget all of it** under **Watch**, Microsoft 365, and under **Into Azure**, if you signed in there.
3. Close it, also by the clock.
4. Delete the folder you unpacked, `%APPDATA%\Rune Systems\RuneCloud`, and RuneCloud in the Start menu if it's there.

The Azure CLI, Terraform and the GitHub CLI stay, with their own sign-ins. `az logout` ends the Azure one.
