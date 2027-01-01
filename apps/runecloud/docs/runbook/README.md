# RuneCloud runbook

How to do each thing in RuneCloud, step by step, with a picture of where you are. The [readme](../../README.md) explains how each part
works and what its limits are. This is for when you have something to do.

Every picture is of Contoso, a company that doesn't exist. You can look around in it yourself: see [The demo](1-start.md#the-demo).

| Chapter | What's in it |
|---|---|
| [1. Getting started](1-start.md) | The demo, setup, signing in, the roles you need, the first read, Home and Focus |
| [2. What's there](2-explore.md) | Inventory, owners, blind spots, history, retirements and logs |
| [3. The network](3-network.md) | The map, what can reach what, firewalls and their rules, addresses, private endpoints, designing and building |
| [4. Security](4-security.md) | Findings, compliance, the landing zone check, and who has access |
| [5. Costs](5-costs.md) | Spending, jumps, clean-up and machine sizes |
| [6. Watching](6-watch.md) | Being told what's new, and Microsoft 365 incidents |
| [7. Changing things](7-change.md) | Repos, drift, taking things over, plans, tasks, new workloads, running a change, and production |
| [8. Moving things](8-move.md) | From VMware or Hyper-V, inside Azure, to another tenant, backups, recovery, zones, and leaving a subscription |
| [9. Telling people](9-reports.md) | Reports and asking a model |
| [10. Settings and care](10-settings.md) | Settings, your rules, the terminal, logs, what an administrator can lock, and removing it |
| [11. When something's wrong](11-trouble.md) | What to check, by what you see |

## Three things to know first

1. **It only reads until you say otherwise.** Two switches in Settings, both off, let it propose changes and run them. Nothing ever runs
   without you reading and approving that exact change.
2. **A gap is never shown as nothing.** If RuneCloud couldn't read something, it says so, on the page and under
   [Blind spots](2-explore.md#see-what-you-cant-see). "Can't tell" is an answer, and it isn't a yes.
3. **Nobody else hears about it.** What you note, put off, excuse or plan stays on your PC until you send it to someone.

## A routine that works

| When | What | How long |
|---|---|---|
| Each morning | **Home**. Go through **What needs you**: open it, mark it done, put it off, or note who has it | 5 minutes |
| Each week | The **Weekly status** report to your manager. **Drift**, for what was changed by hand. **Blind spots**, for new ones | 20 minutes |
| Each month | The **Monthly summary** and **Savings** reports. Write to owners under **Clean-up**. Look at **Sizes** | 1 hour |
| Each quarter | **Access** and its review document. The **Compliance scorecard**. **Retirements**. **Recovery** and **Zones** | Half a day |
| Before a change | Open the plan under **Plans**. For production, fill in the change request | 15 minutes |

## Keys

| Key | Goes to | Key | Goes to |
|---|---|---|---|
| F5 | Read Azure again | Ctrl+F | Search |
| Ctrl+1 | Home | Ctrl+8 | Ask |
| Ctrl+2 | Inventory | Ctrl+9 | Settings |
| Ctrl+3 | Blind spots | Ctrl+0 | Setup |
| Ctrl+4 | Costs | Ctrl+O | Open a plan |
| Ctrl+5 | Drift | Ctrl+T | Tasks |
| Ctrl+6 | Repos | Ctrl+R | Changes |
| Ctrl+7 | Plans | Ctrl+E | Reports |
| Ctrl+N | Network | Ctrl+G | Findings |
| Ctrl+H | History | Ctrl+Shift+G | Compliance |
| Ctrl+U | Access | Ctrl+Shift+R | Retirements |
| Ctrl+M | Within Azure | Ctrl+Shift+M | Into Azure |
| Ctrl+Shift+E | Exit | Ctrl+Shift+N | New workload |
| Ctrl+Shift+F | Focus | Ctrl+L | RuneCloud's own logs |
| Ctrl+` | Terminal | Esc | Back |

The pictures are taken by [a script](../pictures), so they can all be taken again when something changes.
