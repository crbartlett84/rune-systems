# 6. Watching

[Runbook](README.md) | Before: [5. Costs](5-costs.md) | Next: [7. Changing things](7-change.md)

## Be told what's new

![Watch, turned on: when it last checked, Microsoft's notices, and what's new](../watch.webp)

1. **Home**, **Watch**, **Turn it on**.
2. Choose how often, and which things give a notification. All of them are listed either way.
3. Turn on **Start with Windows** if you want it there every day.
4. Close the window. RuneCloud stays by the clock, and the icon there opens it again.

What's already so when you turn it on is the starting point, not news. It only watches while the PC is on and the sign-in works. For
what can't wait, set up alerts in Azure Monitor.

**To stop it:** **Turn it off** on the same page.

## Change what counts as a jump in cost

At the bottom of Watch: at least how much more than usual, and at least how much a day. It has to pass both.

## Hear about Microsoft 365

![Watch with an Exchange incident opened: what it does to people, and what Microsoft is doing](../watch-365.webp)

The Azure sign-in can't ask for these, so this needs an app registration once.

1. **Watch**, **Microsoft 365**, **Set it up**.
2. **Copy the commands**, and have someone with Cloud Application Administrator run them in PowerShell. They make an app that only your company can use, with one permission to read service health.
3. Paste its **Application ID**, then **Sign in**. Your browser opens. Use an account with a role like Service Support Administrator.
4. Turn on **Stay signed in on this PC** if you don't want to do that each time.

**Forget all of it** removes it here. Deleting the app in Entra ends it for everyone.
