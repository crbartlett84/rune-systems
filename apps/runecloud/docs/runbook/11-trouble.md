# 11. When something's wrong

[Runbook](README.md) | Before: [10. Settings and care](10-settings.md)

| You see | Usually | Do this |
|---|---|---|
| **Not signed in**, or the sign-in has run out | It's been a while, or a company rule ended it | Choose it at the top right, and sign in again |
| "This sign-in can't see a single subscription" | Your role is in PIM and not switched on | Switch it on, wait a minute, press F5. Your last inventory stays until then |
| Fewer resources than you expected | You can't see a subscription, or a focus is on | Look for a name in orange at the top, then at **Blind spots** |
| A subscription you can open in the portal says it's empty | A new role can take an hour to reach Azure's search | Wait, and read again |
| Costs are missing | Azure users may not see charges | A billing administrator has to allow it. **See why** has Azure's own words |
| Costs say "Too soon" | It's the first three days of the month | Wait, or look at last month |
| Everything is **Not in Terraform** | The state wasn't read | **See why** on Drift. Add the state's storage account under **Repos** |
| **Can't tell**, from one machine to another | A firewall in between has rules RuneCloud doesn't have | [Give it the rules](3-network.md#give-it-a-firewalls-rules) |
| RuneCloud says yes, and it still doesn't connect | The machine's own firewall, or nothing listens | Check on the machine. Then **Ask Azure** |
| A plan file won't open | Terraform isn't on this PC, or it's from a newer one | `terraform show -json plan.tfplan > plan.json`, and open that |
| A change won't run | It says which reason | Read it. An approval lasts a day, and lapses if anything changed |
| A change stopped halfway | One step failed | **Changes** says what was done and what wasn't. Fix the cause, then **Plan again** |
| "RuneCloud closed while it ran" | The PC slept or RuneCloud was closed | Plan again, and see what's left to do. For a move, **See where everything is** |
| A script says it's a different person | Azure PowerShell has a sign-in of its own | Sign in under **Setup**, Azure PowerShell |
| vCenter's certificate changed | It was renewed, or something is in between | Ask your VMware admin for the fingerprint before you go on |
| No notifications | Windows or your company turned them off for RuneCloud | Windows Settings, Notifications. They're listed on **Watch** either way |
| The pages are right and the numbers look old | It hasn't read since | The top of Home says when. Press F5 |

## Before you ask for help

1. Press F5 and try again.
2. **Blind spots**, for what couldn't be read.
3. Ctrl+L, **Diagnostic**. The newest lines are first. The request ID is what Microsoft's support wants.
4. Try the same thing in [the demo](1-start.md#the-demo). If it goes wrong there too, it's RuneCloud.
5. Open an issue at [github.com/crbartlett84/rune-systems](https://github.com/crbartlett84/rune-systems/issues), with the version from the audit log and what you did. **Copy with names hidden** first.
   That page is public, so leave out names, IDs and anything about your company.
