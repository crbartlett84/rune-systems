# 1. Getting started

[Runbook](README.md) | Next: [2. What's there](2-explore.md)

## The demo

Look around, show someone, or practise, without Azure.

1. Open RuneCloud. Before it has read anything, **Look around with made-up data** is on Home and on Setup. Later it's in **Settings**, under **The demo**.
2. A second window opens, with **Demo** beside the name. It reads Contoso by itself, which takes a few seconds.
3. Try anything. Approve a change, take access away, turn on Watch.
4. **Close the demo** on Home ends it. Next time it starts fresh.

The demo is a copy of its own. It doesn't use your settings or your sign-in, it can't connect to anything but this PC, and it
doesn't start programs, so planning with Terraform, running scripts, reading Hyper-V and the terminal aren't in it. Or start it from a
command line: `RuneCloud.exe --demo`.

## Set it up

![Setup, with everything ready: the Azure CLI, Terraform, the sign-in, GitHub, and two things that are optional](../setup.webp)

**You need:** Windows 10 or 11, and an administrator once, for the Azure CLI.

1. Unpack the zip into a folder of its own and run `RuneCloud.exe`. It opens on **Setup**.
2. Choose **Set it all up**. It installs what's missing, one after another, in windows you can see and answer. Or use the button on each step.
3. **Terraform** is for opening saved plans, planning changes and writing code. If you don't do any of that, say you don't need it.
4. If you have more than one tenant, type yours in **Tenant** before you sign in, like `contoso.com`.
5. **Sign in.** Microsoft's own window opens. RuneCloud never sees your password.
6. If your access comes from PIM, switch your roles on first. What isn't on can't be read.
7. Choose **Read Azure**.

**If winget is blocked** where you work, each step links to the maker's page. Install it that way, and RuneCloud looks again when you come back.

**To sign in as someone else**, choose the name at the top right, then **Sign in as someone else**.

## The roles you need

Start with **Reader** on your subscriptions, best given on the management group above them. Everything else adds to that.
Without one of these, the rest still works, and [Blind spots](2-explore.md#see-what-you-cant-see) names what's missing.

| For | Role or permission | Where |
|---|---|---|
| Almost everything | Reader | Subscriptions, or the management group above them |
| Which subscriptions exist | Management Group Reader | The top management group |
| When secrets and certificates end | Key Vault Reader | Each vault. It shows names and dates, never values |
| When app sign-ins end, and who's in groups | Directory Readers | Entra |
| When people last signed in | Reports Reader, and Entra P1 | Entra |
| Costs | Cost Management Reader, or Reader | Subscriptions |
| How busy machines are | Monitoring Reader, or Reader | The machines |
| Security and compliance | Security Reader | Subscriptions |
| Asking logs | Log Analytics Reader | The workspace |
| Backups and Site Recovery | Backup Reader, Site Recovery Reader, or Reader | Your vaults |
| Terraform's state | Storage Blob Data Reader | The storage account it's in |
| Azure Virtual Network Manager's rules, and asking Azure about a route | Network Contributor, or a role of your own with [four permissions](../../README.md#network) | Networks |
| A model in Microsoft Foundry | Foundry User | The resource |
| Opening pull requests | Contribute to the repo and its pull requests | GitHub or Azure DevOps |
| Running a change | Whatever that change needs | Where it happens |

## Home, each day

![Home: what needs you, what the month costs, what ends soon and what changed](../home.webp)

1. **Read again**, or F5, if it says it was read a while ago.
2. Go down **What needs you**, from the top. Red comes before orange. **Look** opens the page it's about.
3. When you've dealt with one, choose **...** beside it:

![A line opened with the three dots: done, put it off, or give it to someone](../needs-you.webp)

| Choose | And |
|---|---|
| **Done** | It goes, unless it changes |
| **A day**, **A week**, **A month** | It's away until then |
| A name, then **Note it** | You see who has it. RuneCloud doesn't tell them |

4. Below it: what the month costs, what ends in the next 60 days, and what changed lately. **By hand** means a person did it and not a pipeline.

If a line comes back after **Done**, something about it changed. Look again.

## Look at one part only

![Making a focus called Payroll, with one subscription in it](../focus-make.webp)

1. Choose **Everything**, beside the name at the top, or press Ctrl+Shift+F.
2. **New focus**, and give it a name.
3. Pick subscriptions, resource groups or tags. The number beside the search says how much is in it.
4. **Make it and use it.**

![Home with the focus on: 40 of 122 resources, with their own list and costs](../focus.webp)

While it's on, its name is at the top in orange. Choose it to go back to **Everything**. Network, Access, Reports and every safety check
still go by all of Azure, so a focus never hides a reason not to do something.

## Find something

Type a name, kind, tag or address in the box at the top, or press Ctrl+F. It looks through everything, also what's folded in.
