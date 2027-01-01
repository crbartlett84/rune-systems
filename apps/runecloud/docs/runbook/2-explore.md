# 2. What's there

[Runbook](README.md) | Before: [1. Getting started](1-start.md) | Next: [3. The network](3-network.md)

## Look something up

![The inventory: every resource, with what couldn't be read at the top](../inventory.webp)

1. **Explore**, **Inventory**.
2. Pick a subscription or a kind, or search.
3. Choose a line. Its settings, owner, cost, Terraform address and what's in it open on the right.

![A key vault opened: who owns it, what it costs, where it is in Terraform, and when its secrets end](../inventory-one.webp)

- Small things, like network cards and disks, are folded in under what they belong to. **+3** on a line opens them.
- Right-click a line to copy its ID, open it in the portal, or put a command that only looks in the terminal.
- **Not fully read** means there's more in it than RuneCloud could see.

## Find who owns what

![Owners: each resource group, who it belongs to, and the ones with nobody](../owners.webp)

1. **Inventory**, **Owners**. The ones with nobody are first.
2. **Set**, type a name or address, **Save**.

Names come from tags like `owner`. One you set here stays in RuneCloud and changes nothing in Azure. To fix it for everyone, put the tag on
the resource group. The report **Resources with no owner** is a list to send round.

## See what you can't see

![Blind spots, by reason, each with what would fix it](../blind-spots.webp)

Do this after the first read, and when the number on **Explore** goes up.

1. **Explore**, **Blind spots**.
2. Read **What would fix it**. If a role waiting in PIM would, it says which. Switch it on and read again.
3. If it's as it should be, choose **I know about this**, say why, and **Mark as known**. It comes back if the reason changes.

| It says | It means | Usually fixed by |
|---|---|---|
| **No permission** | Azure said no | The role it names |
| **Out of sight** | Azure gave no error, but something else points at it | Reader there, or asking who runs it |
| **Network blocked** | It only answers on another network | Reading from a network that can reach it |
| **Cut short**, **Didn't work** | It stopped or broke on the way | Reading again |
| **Mentioned, not found** | Something points at it, and it isn't there | Taking out what points at it |

## See what changed

![History: a week ago compared with now, with what's new, deleted and changed, and by whom](../history.webp)

**You need:** RuneCloud to have read Azure on both days. It keeps a snapshot each day it reads.

1. **Explore**, **History**.
2. Choose **Yesterday**, **A week ago** or **A month ago**, or **Other days** for any two.
3. **Copy as a table** pastes into Excel.

**Can't be seen any more** isn't the same as deleted. It means you lost access to where it was. Azure says who did something for 14 days, so
older changes may have no name.

## See what Microsoft is ending

![Retirements, by how soon: one already over, one within 90 days](../retirements.webp)

1. **Explore**, **Retirements**.
2. Open a line to see which of yours are on it, and what to do.
3. **Report** makes **Retirements ahead**, for whoever plans the work.

Microsoft retires more than these lists say. An empty page isn't proof.

## Ask the logs

![What the firewall turned away in the last day](../logs.webp)

**You need:** Log Analytics Reader on the workspace.

1. **Explore**, **Logs**. Pick the workspace.
2. Pick a question on the left. Grey ones need a log that this workspace doesn't get, and say which.
3. Choose how far back, and type an address or name to see only what mentions it.
4. **Ask.** If that costs money, it says about how much first and waits.
5. **Copy as a table** or **Save as CSV**. Answers aren't kept.

To write your own, choose **Write your own**, in Kusto. Give it a name and **Keep it**.

### Find out what isn't sending logs

![Who sends logs: seven things that send none, one that couldn't be asked, and three that do](../logs-senders.webp)

1. **Who sends logs**, **Ask them all**.
2. Go through **Sends no logs**. If something happens there, nobody can look it up afterwards.

### See what logs cost and how long they're kept

![What's kept: each table, how much came in, whether it's charged for and for how long it's kept](../logs-kept.webp)

**What's kept** lists the tables by size. A warning at the top means something stopped coming in.
