# RuneCloud

What's in Azure, what's there that you can't see, what it costs, and what a Terraform plan would really do. For Windows. Run
`RuneCloud.exe`; there's nothing to install for the app itself. **It only reads, until you turn on more.** One switch lets it
open draft pull requests. Another lets it run a change you've read and approved. Both are off to begin with.

![RuneCloud's home page: an Azure outage, 11 blind spots, what the month costs, what has drifted from Terraform, secrets about to end, and what changed lately](docs/home.webp)

Every picture here is of Contoso, a company that doesn't exist.

**How do I…?** The [runbook](docs/runbook/README.md) has every feature step by step, with pictures. This page explains how each part works and where its limits are.

## The demo

Choose **Look around with made-up data** to try all of it without Azure. It's on Home and Setup until RuneCloud has read something, and in Settings
after that. Or run `RuneCloud.exe --demo`. A second window opens, marked **Demo**, and reads a company called Contoso that doesn't exist.

The demo can't reach anything but your own PC. It has settings of its own, which it empties each time it starts, and it doesn't use your sign-in. It
doesn't start other programs either, so Terraform, scripts, Hyper-V and the terminal don't work in it. It says so where you'd use them.


## Setup

The first time, RuneCloud opens on **Setup**, which checks three things and can do each for you:

1. **Azure CLI**, which holds your sign-in. Installing it needs an administrator.
2. **Terraform or OpenTofu**, for opening saved plan files, planning changes, and writing code for what isn't in Terraform yet. If you don't do those, say you don't need it.
3. **Signed in to Azure.** It asks Microsoft whether the sign-in still works, not only whether there is one.

Installs go through Windows' own installer, winget, in a window where you can see and answer it. If winget is missing or
your company blocks it, Setup links to each maker's page and looks again when you come back. Who you're signed in as is
always at the top of the window. Only the public Azure cloud works so far, not the government or China ones.

### New versions

Once a day RuneCloud asks GitHub which releases there are, and says so on Home when there's a newer one. It sends nothing about
you or your company, and downloads nothing. You can turn it off in Settings. If GitHub can't be reached it says nothing.
A copy from the Microsoft Store is kept up to date by the Store, so it doesn't ask.

## Finding your way

Everything is in seven parts on the left: **Home**, **Explore**, **Security**, **Costs**, **Change**, **Migrate** and **Reports**.
The pages in a part are along its top. Ask, the terminal and Settings are at the top right.

**What needs you**, on Home, is one short list: outages, urgent security findings, secrets about to end, things changed by hand,
budgets that run over, exceptions that end, an exit that's due, things Microsoft retires, private endpoints that don't work, changes waiting for approval and new blind spots. The **...** beside a line says it's done, puts it off for a
day, a week or a month, or notes who has it. A line that changes comes back. This stays on your PC and tells nobody.

### Focus

![Home, showing only the payroll subscription: 40 of 122 resources, with its own list, costs and changes](docs/focus.webp)

**Everything**, beside the name at the top, or Ctrl+Shift+F. A focus is a name for some subscriptions, resource groups or tags. While
it's on, Today, Inventory, History, Blind spots, Findings, Compliance, Costs and Drift show only that part. Findings that aren't about one
resource stay in, because they count everywhere. RuneCloud still reads and watches all of it, and Network, Access, Reports and every
safety check go by all of it. Azure only gives costs by the day for a whole subscription, so a focus on part of one leaves those out.

In the inventory, network cards, disks, extensions and addresses are folded in under the machine they belong to, and what Azure
made by itself under what it made it for. **+3** opens them. Searching, or picking a kind, always looks through all of them.

## Inventory and blind spots

![Blind spots: a subscription that only shows up because a network points at it, and a key vault with no permission, each with what would fix it](docs/blind-spots.webp)

Sign in and choose **Read Azure**. RuneCloud lists every resource, when secrets, certificates and app sign-ins end, and
what changed in the last 14 days, with who did it.

Azure leaves out what you aren't allowed to see, and mostly doesn't say so. RuneCloud does. Every question it asks ends
as an answer or as a **blind spot**, with the reason and what would fix it:

| | |
|---|---|
| **No permission** | Azure said no, like a key vault whose secrets you can't list |
| **Network blocked** | It only answers on another network |
| **Out of sight** | Azure gave no error, but something else points at it, like a peering into a subscription you can't see |
| **Cut short** | Some came back, then it stopped |
| **Didn't work** | Something broke on the way |
| **Mentioned, not found** | Something points at it, but it isn't there |

If you expected one, choose **I know about this** and say why. It moves to the known ones, and comes back if the reason
changes. If a role waiting in PIM would fix it, RuneCloud says which.

It can't list a thing that nothing mentions and that Azure doesn't show you.

## Access

![Fourteen things worth a look at Contoso, from an account that can reach every subscription to a role given twice](docs/access.webp)

Ctrl+U. Who can do what in Azure, and what looks like more than they need. It reads when you ask it to, takes a few
minutes in a large company.

It puts three lists together: the roles in Azure at every level, what's waiting in PIM, and who's in each group in Entra,
however deep. Each role is weighed by what it allows, not by its name, so a role your company made that can do anything is
shown as one.

**Worth a look** has what stands out, the worst first:

- Someone who can reach every subscription, or an app that can give access to others.
- More than three people who can give access to a subscription, or only one.
- Accounts that are turned off, deleted, from another company, or not used for 90 days.
- Strong access that's always on, and strong accounts that changed nothing in 90 days.
- Roles given twice, given to a person and not a group, or given to a group with nobody in it.

**People and apps** lists everyone with all they hold, and through which group. **By place** shows everyone who reaches a
subscription or resource group, wherever their access was given. **Copy as a table** pastes into Excel with a column to
decide in, and **Review document** makes a Word file with room to decide on each line and sign.

### Taking access away

![A change waiting for approval: Priya Nair loses Owner on a resource group and can still do the same there](docs/take-away.webp)

**Pick** a role on any of the three, or everything a finding lists, then **Review taking them away**. It goes to
[Changes](#changes) and is approved there like anything else, with a change request if it touches production.

Before you approve, it says what losing it means: who's in the group, whether an app runs on it, when they last changed
something, and whether they can still do the same another way. It won't take away your own access, or leave a subscription
with nobody who can always give access. Right before it runs, every role is read again, and if one has changed, nothing
happens.

**Give it back** on a finished change puts back the same role, for the same account, in the same place, with an approval of
its own. A deleted account can't be given anything.

It only does roles that are always on in Azure. PIM looks after its own, and who's in a group is changed in Entra.

### What it can't see

What can't be read is a blind spot, never an empty list. If you can't see who's in a group, it says so, and nobody is called
deleted unless Entra was asked and didn't know them. You need Reader in Azure and Directory Readers in Entra. Last sign-ins
also need Reports Reader and an Entra P1 licence.

It doesn't cover access inside databases, storage keys, Entra roles other than global administrator, or groups people can
join through PIM.

## Security

![What to fix at Contoso, with four things first: an attack that may be going on, a way in to a key vault, and two machines the internet can reach](docs/security.webp)

Ctrl+G. What Microsoft Defender for Cloud and Azure Advisor found, in the order that matters where you are. RuneCloud reads it
after each inventory, and changes nothing.

- **First:** an alert that may be an attack, a way in that Defender has traced, something serious the internet can
  reach, or anything Defender itself calls a critical risk.
- **Next:** serious, or open to the internet, but not both.
- **When there's time:** the rest.

Open one to see why it matters, how to fix it, and why each resource is where it is in the list. RuneCloud works out what the
internet can reach from your networks and firewall rules, the same way **Can this reach that?** does. If it can't tell, it
says so.

**Advisor's other tips** are about reliability, speed and running things well. Its cost tips are left out, because Costs
covers waste. Anything someone dismissed or put off in Azure is left out too.

**What's protected** shows which Defender plans are on in each subscription. Defender only looks closely at what they cover,
so a short list can mean nothing is wrong, or that nobody is looking. A subscription Defender says nothing about is a blind
spot. Attack paths need the Defender CSPM plan.

You need Reader or Security Reader. It doesn't cover Microsoft Sentinel, Defender XDR, or anything that isn't in Azure.

## Compliance

![Compliance at Contoso: CIS Azure Foundations by RuneCloud, two standards by Defender, and one subscription being excused from a check, with a reason and an end](docs/compliance.webp)

Ctrl+Shift+G. How your Azure stands against the standards an auditor asks about, side by side. It reads when you ask it to, then
about once a day, and changes nothing.

- **CIS Azure Foundations 6.0.0** is checked by RuneCloud, from settings it reads. The numbers are CIS's and the words are
  RuneCloud's. It doesn't come from CIS, so keep the benchmark itself next to it for an audit. Checks of what you have none of,
  like Databricks, aren't counted.
- **Landing zone** is RuneCloud's own check of what everything stands on. See below.
- **Everything else is Defender's own answer**: Microsoft's benchmark, which is on by itself, and any you switch on, like CIS, NIST
  CSF, NIST 800-53, ISO 27001, SOC 2 or Canada's PBMM. Those need a paid Defender plan on the subscription. Switch them on in the
  portal, in Defender for Cloud under Environment settings, then Security policies.

| Result | What it means |
|---|---|
| **Met**, **Not met** | It was checked |
| **Can't tell** | Something it needs couldn't be read. It's never called met |
| **Check by hand** | Neither RuneCloud nor Defender can see it. It says where to look, and you can say what you found |
| **Excused** | Someone gave a reason and an end date. It isn't counted as met |

Open a check to see what's wrong with which resource. **Excuse it** covers one resource, and **Excuse all of it** the whole
check. Both need a reason and last a year at most. When one ends, it counts as not met again, and it's on Today two weeks
before. Something that's plainly wrong can be excused, but nobody can say it's met.

What people say here stays on this PC, for one tenant at a time, and isn't sent to Defender. An exemption made in Defender
shows as one. The **Scorecard** report has all of it for an auditor. Some checks also use what's read under Findings and Access.

You need Reader, and Security Reader for Defender's part. Entra's security defaults need more than the Azure CLI usually has, so
that one often can't be told.

### Landing zone

![The landing zone check at Contoso: 7 of 30 in place, and what isn't, from policies to how offices get in](docs/ground.webp)

Thirty checks, after what Microsoft describes for an Azure landing zone, in RuneCloud's own words: how subscriptions are
arranged, which policies reach each one, who's in charge, the network, whether anyone hears when something happens, and how
changes are made. A policy that's there but only looks counts as not met. What couldn't be read is never called met, and some
can only be checked by a person.

Your design may differ on purpose. Excuse that check and say why. Subscriptions on the Exit page aren't looked at.
**Readiness report** is the whole of it, for whoever decides if workloads can go in.

## Network

![Contoso's networks: a hub with a firewall and a gateway, six networks peered with it, one that can't be opened, and two offices, one of them cut off](docs/network.webp)

Ctrl+N. Everything here comes from settings RuneCloud has already read. It sends no traffic.

**Map** shows your networks, their subnets and what joins them, with what's worth a look above it: addresses used twice, a
peering or connection that's down, a subnet that's nearly full, one with no security group, a route to an address nothing
has. A network you can't open is on it too, with the addresses its peering gives away. Save it as a picture, or as a
[draw.io](https://www.drawio.com) file where every network and subnet is a shape you can move.

**Can this reach that?** follows traffic from a machine, subnet, address or the internet to another, on a port, through
security groups, routes, peerings and firewalls, and back again.

![A partner's machine to a reports server: yes, step by step through a Palo Alto firewall, which was asked and agrees](docs/reach.webp)

The answer is yes, no or can't tell. **Can't tell** means part of the way can't be seen: a firewall whose rules RuneCloud
doesn't have, a route table you have no access to, or the far side of a gateway. RuneCloud never turns that into a yes. It
doesn't check firewalls inside a machine, or whether anything is listening.

If a network has IPv6 too, choose IPv4 or IPv6 before you check, because the answers can differ. IPv6 only gets out to the
internet when something is set up for it, Virtual WAN doesn't carry it, and a route that sends all IPv4 through a firewall
does nothing for IPv6. The map says where that last one happens. Two things are always "Can't tell": ping over IPv6 through
a security group, which Azure doesn't support, and IPv6 through Azure Firewall, which is still a preview.

![The same machine and port over IPv6: no, because its NAT gateway only takes IPv4](docs/six.webp)

It follows traffic through Virtual WAN hubs too: their route tables, routing intent, firewalls and the sites joined to them.
Rules from Azure Virtual Network Manager are read as well, and come before security groups, as they do in Azure.

![One machine to another through a Virtual WAN hub: yes, by way of the firewall inside the hub](docs/hub.webp)

**Ask Azure**, under an answer, has Network Watcher say which rule and route it would use at each running machine. It works
from what's in force now, sends no traffic and changes nothing. If Azure disagrees, RuneCloud says so, and to go by Azure. It's for IPv4 only.

Some of this needs more than Reader. Network Contributor has the first three, or make a role of your own with these:

| For | Permission |
| --- | --- |
| Network Manager's rules | `Microsoft.Network/virtualNetworks/listNetworkManagerEffectiveSecurityAdminRules/action` |
| Ask Azure, rules | `Microsoft.Network/networkWatchers/ipFlowVerify/action` |
| Ask Azure, routes | `Microsoft.Network/networkWatchers/nextHop/action` |
| Cloud NGFW, changes that wait | `PaloAltoNetworks.Cloudngfw/localRulestacks/getChangeLog/action` |

Without them, everything else still works, and Blind spots says what's missing.

**Firewalls** shows what the firewalls on your routes let through.

![An Azure Firewall with 16 rules, an address RuneCloud has no rules for, and a Palo Alto with its rules listed](docs/firewalls.webp)

- **Azure Firewall** rules are read with everything else: the policy, the one above it, and older rules kept on the firewall
  itself. If you can't see all of them, it says so and answers can't tell.
- **Cloud NGFW**, Palo Alto's service inside Azure, is read the same way when its rules are in an Azure rulestack. Rules
  someone changed don't count until they're deployed, so while a change is waiting, answers can't tell. If Panorama or
  Strata Cloud Manager keeps its rules, RuneCloud says so and doesn't read them.
- **Palo Alto** machines aren't Azure's, so RuneCloud has to be given its rules. Open a configuration file saved from the firewall, or
  connect to it with its management address and an API key. A firewall run by Panorama leaves Panorama's rules out of its
  own file, so connect to that one.

RuneCloud only reads a firewall. Use the key of an administrator who can only read. The key is sent only to the address you
give, only if Windows trusts its certificate, and it's gone when RuneCloud closes unless you choose to keep it. Users and
passwords in the configuration are left out. After an answer, **Ask** has the firewall say which rule it would use.

Rules that go by name, application or who's signed in can't be settled from addresses alone, so those answer can't tell.

![A Cloud NGFW with its rules listed in order, and another whose rules are kept in Panorama](docs/ngfw.webp)

**Rules** goes through the rules of an Azure Firewall, or of a Cloud NGFW whose rules are in Azure. It only suggests, and never changes a
firewall.

![A firewall's rules: one that can go because another does the same, one nothing used, and one that lets through far more than it needs](docs/rules.webp)

| | |
|---|---|
| **Can go** | Another rule does the same, so taking it out changes nothing |
| **Not used** | The firewall's own logs have nothing for it, for as long as they go back, up to 90 days. Ask its owner first, because a rule for the end of the year or a recovery looks like this too |
| **Look at** | An earlier rule says the opposite, or lets it through before its names are checked, or it uses a list you can't see |
| **Too wide** | It lets through more than it seems to need, with what the logs saw it used for |

What can go and what never gets its turn follow from the rules alone, and RuneCloud only says so when it's sure. For what isn't
used, the firewall has to send its logs to Log Analytics. If one kind of log is off, or they only go back days, it says that and
doesn't call anything unused. Mark what you want to take out or keep, and open it as a document or copy it as a table.

**Moving to a new firewall** shows what won't come along by itself, for Strata Cloud Manager, Panorama or an Azure rulestack, and holds
the old rules against another firewall whose rules RuneCloud has: which do the same, which don't, and what the new one lets
through that the old one stops. That goes by the rules and sends no traffic, so test the ones that matter for real.

**Addresses** lists every range in use and finds free ones of the size you need. It only knows what Azure knows, so check
with whoever runs your addresses first.

![An address plan: which block is for what, how full each is, and free addresses with a place for their recovery copy](docs/plan.webp)

An **address plan** there says which blocks are for production, for testing, for shared things and for recovery. Start from what's in
use, or put it in your rules file as `address_plan`, so a whole team has the same one. A block can be mirrored: the copy of
10.80.4.0/24 in a mirror of 10.80.0.0/17 at 10.80.128.0/17 is 10.80.132.0/24. Production and testing can also have the **same places**, so
something at 10.81.4.0/24 in testing gets 10.80.4.0/24 in production, and nothing else is offered that. RuneCloud then shows networks that are outside the plan,
in the wrong block or in the wrong region, and recovery copies that don't line up. It only offers addresses whose copy has room too.
**Hold it** keeps addresses for something that isn't there yet. That stays on this PC, and isn't told to Azure.

**Private endpoints** checks that each one works: it's approved, there's a private zone for its name, the name is in it, and the name
leads to that endpoint and nowhere else.

![Private endpoints at Contoso: one that nobody approved, one whose name leads to an old address, and zones that some networks can't see](docs/private.webp)

It also finds zones that a network asking Azure for names can't see, the same zone made twice, names that lead nowhere, and
services that have a private endpoint and are open to the internet too. It goes by what's set up in Azure and looks nothing up.
What your own DNS servers pass on can't be told, and it says so.

**Design** plans a new way in for your offices, a new firewall, or both, for one or more Virtual WAN hubs. It changes nothing.

![A design for one hub: how it is now, and after with SD-WAN machines and a new firewall, and what to look at first](docs/design.webp)

You pick how offices come in (SD-WAN machines in a network of their own, in a second hub, tunnels to Azure's VPN gateway, or one
product that's both), what checks the traffic (Azure Firewall, Palo Alto Cloud NGFW, or Check Point, Fortinet or Cisco machines),
and which traffic goes through it. RuneCloud then shows:

- **What it checked**: what's in the way, what to look at first, what only a person can answer, and what's fine. That covers the
  hub's size and kind, route tables and routes that routing intent doesn't allow, BGP numbers and peers, addresses used twice,
  networks that use the old firewall as their DNS server, and what the old firewall does that the new one has to do too.
- **The picture**, now and after, for each hub, with free addresses for the new network.
- **The order** to do it in, what people notice at each step, and how to go back.
- **What it costs** a month at Azure's public prices. What the makers charge isn't in there, and it says so.

Azure doesn't keep a hub's old routes once routing intent is on, so the **Network design** report has a copy of how each hub
routes now. What Azure allows comes from Microsoft's documentation as it was in December 2026, so check it again before you build.

The **as-built document** is one of the reports: the picture, every network, subnet, joining, route, firewall and rule, as Word or a web
page.

**Build** takes a design and turns it into steps: make the new things next to what's there, start BGP, send the internet through the
new firewall, then private traffic, then take the old firewall away. Each step is a pull request of its own.

![A build: how the hub routed is saved, what has to keep working and what the next step would do to it, and the steps](docs/build.webp)

- **How it routes now** is read from Azure and kept, because Azure keeps no copy once routing intent is on. If any of it can't be read,
  RuneCloud says what, and won't open the pull requests that switch traffic. It also makes a script that puts the old route tables and
  connections back, for a hub that had no routing intent before. That script has never run on a real hub, so try it on a test hub.
- **What has to keep working** is a list you pick, or that RuneCloud suggests from your networks, offices and old rules. It works out
  whether each gets through now, whether it would after the next step, and whether it still does afterwards. It goes by rules and
  routes and sends no traffic, so where it can't tell, try it and say how it went. If something would stop, or did, the next step waits
  until it's fixed or you say it's meant.
- **The code** is for Microsoft's azurerm provider, 4 or 5. A hub has one routing intent, so RuneCloud changes the one your Terraform
  already has, or imports the one in Azure. If it's inside a module, it tells you what to change there. You can have Terraform plan it
  on your PC first, and nothing is opened until you've read it.
- **Go back** writes the pull request that points the hub at the old firewall again.

It knows Azure Firewall, and Palo Alto's Cloud NGFW with rules in Strata Cloud Manager, Panorama or Azure. Other makers' machines inside a
hub, or an SD-WAN in a second hub, have no Terraform from Microsoft. Make those with the maker's template, and RuneCloud
does the steps after. It can't read rules in Strata Cloud Manager, so with those it can't tell what would get through.

## Logs

![What the firewall turned away in the last day, with who wanted what, how often, and which rule said no](docs/logs.webp)

**Logs**, under Explore, asks Azure's own logs, in Log Analytics. It goes by your Azure sign-in, and needs Log Analytics Reader
on the workspace, or Reader where the workspace allows that.

**Questions** has 23 that are ready to ask: what the firewall turned away, which of its rules are used, which VPN tunnel dropped,
who couldn't sign in, who deleted something, who changed access, who uses the key vaults, which machines went quiet and more.
The grey ones need logs that the workspace doesn't get, and say what would send them. Pick how far back to look, and fill in an
address or a name to only see what mentions it. **Show the query** has the question in Kusto, to use elsewhere. You can write
your own too, and keep it.

Asking most tables is free. Tables on the Basic or Auxiliary plan cost money for each GB a question goes through, so RuneCloud
says about how much that is first, and waits for a yes. It takes 1,000 rows at most, and says so when there are more, or when Azure only
answered part of it. An answer stays in the window until you save it. The logs RuneCloud keeps itself only say that you asked, not what came back.

**What's kept** lists the tables in a workspace, how much came in over 31 days, what's charged for, how long it's kept, and what
stopped coming in. **Who sends logs** asks your firewalls, key vaults, gateways, apps and subscriptions where their logs go, and
lists the ones that send them nowhere. If something happens there, nobody can look it up afterwards.

## Retirements

![What's ending at Contoso: one thing already over, one within 90 days, and machine sizes that go in 2028 and 2029](docs/retirements.webp)

Ctrl+Shift+R, under Explore. What Microsoft is taking away, when, and what of yours is on it. It comes from Azure Advisor, from
Microsoft's notices to your subscriptions, and from a list of RuneCloud's own that's held against your inventory: older machine
sizes, Azure Disk Encryption, unmanaged and Standard HDD disks, Basic addresses and load balancers, older gateways, flow logs on
security groups, old TLS and Azure Cache for Redis. When a notice gives another date than the list, the notice counts.

Microsoft retires more than these say, and moves dates. An empty page isn't proof that nothing is ending.

## Watch

Turn it on and RuneCloud reads Azure every hour, every 4 hours or once a day, and tells you what's new:

- **Things about to end**, 30, 14 and 3 days before, and when they do
- **Changes by hand** to something Terraform looks after, and things deleted that Terraform still has
- **Open to the internet:** a port other than 80 or 443 open to anyone, a database, vault or cache that takes public connections, storage that allows public files
- **Backups** of a virtual machine that failed, stopped or fell more than a week behind, and new machines with none
- **Defender alerts** above low, and new ways in that Defender has traced
- **New blind spots**, unless you've said you know about them
- **Costs:** a budget at 90% or over, a month heading at least 25% above the last, or a **jump**: one service in one
  subscription costing far more in a day than it usually does, and what may be behind it
- **Microsoft's notices**, checked every half hour
- **Microsoft 365 incidents**, and when they're over, if you've set that up

A jump is measured against the usual day over the two weeks before, up to two days ago, because Azure is still counting
after that. You choose how much counts: at least 25%, 50%, 100% or 200% more, and by at least 10, 50, 200 or 1,000 a day. A
charge that comes every week or month isn't a jump, and one that lasts is mentioned once. Jumps are on Costs and Today too, even with Watch off.

The first look is the starting point, not news. After that, each thing is mentioned once. You can turn off notifications for any of these, and they're still listed.

Closing the window leaves it by the clock while Watch is on. It can start with Windows, out of sight. It only watches while this PC is on and the Azure sign-in still works. If it can't check, it says so. It's no replacement for Azure Monitor alerts on things that can't wait.

Microsoft's notices show up whether Watch is on or not. Outages, maintenance, retirements and security notices for your own subscriptions come from Azure Service Health, and big outages for everyone from [Azure's status page](https://azure.status.microsoft/en-us/status).

### Microsoft 365

![Watch, with Azure's notices, and an incident in Exchange Online opened to show what it does to people and what Microsoft is doing about it](docs/watch-365.webp)

Watch can also list incidents and advisories in Exchange, Teams, SharePoint and the rest. The Azure CLI's sign-in can't ask for
those, so this has a sign-in of its own, through an app registration in your company. Under **Microsoft 365** on the Watch page:

1. **Make the app registration**, once. **Copy the commands** gives five lines for PowerShell with the Azure CLI. They make an app
   called RuneCloud, only for your company, with one permission that needs approving, `ServiceHealth.Read.All`. The app has no
   password, and reads only as whoever signs in. Cloud Application Administrator is enough to run them.
   To do it by hand in Entra: a new registration for this directory only, a **Mobile and desktop** redirect to `http://localhost`,
   the delegated Microsoft Graph permissions `ServiceHealth.Read.All`, `openid`, `profile` and `offline_access`, then **Grant admin consent**.
2. **Paste its application ID.**
3. **Sign in** in your browser, with an account that has a role like Service Support Administrator.

The sign-in is forgotten when RuneCloud closes, unless you turn on **Stay signed in on this PC**, which locks it to your Windows
account. **Forget all of it** removes it here, and deleting the app in Entra ends it for everyone. If it runs out or a
Conditional Access rule stops it, it's listed under Blind spots, and what was read last stays up.

## History

![History: a week compared with now, showing what was deleted, what is new, and which settings changed and by whom](docs/history.webp)

RuneCloud keeps a snapshot each day it reads Azure. **History** (Ctrl+H) compares any two days, or a day with now: what's
new, what was deleted, which settings changed from what to what, and who did it if Azure still says. Under that are the
figures over time: resources, costs, blind spots, machines without a backup, and what's open to the internet.

**Something is only called deleted if RuneCloud could look where it used to be.** If you've lost access, it's listed as
"Can't be seen any more" instead. What you've just gained access to is "Seen for the first time", not new.

Azure tells who made a change for 14 days, so for older ones there may be no name. Every day is kept for 90 days, then the
first of each month for two years. Passwords and keys found in settings are hidden before a snapshot is kept.

## Owners

**Inventory, Owners** lists each resource group and who looks after it, with those that have nobody first. Names come from
tags such as `owner` or `contact`, on the thing or its resource group. You can set one by hand, which stays in RuneCloud
and changes nothing in Azure. Owners also show beside idle costs and missing backups.

## Costs

![Costs: spending each day, this month against last, what went up, and what is paid for and not used](docs/costs.webp)

After the inventory, RuneCloud asks what each subscription has cost this month and last. It shows the month so far, where
it's heading, each day, and the total by subscription, service, resource group, resource or tag. It lists what went up,
your budgets, and what looks paid for and not used: disks nothing is attached to, addresses nothing uses, VMs that were shut
down without being released, empty app service plans, gateways and load balancers with nothing behind them, ExpressRoute circuits
the provider never set up, cut-off private endpoints, and snapshots older than 90 days. **Copy as a table** pastes into Excel.

- You need the Cost Management Reader role, or Reader. With an Enterprise or Customer Agreement, a billing administrator
  also has to let Azure users see charges. A subscription whose costs can't be read is a blind spot, and the total says so.
- Azure's costs run a day or two behind, so comparisons stop two days ago. Azure also limits how fast it answers, so many
  subscriptions take a few minutes.
- These are charges before tax and credits, as Azure shows them. Different currencies are never added together.

### Clean-up

![Clean-up at Contoso: who to write to, what's still to ask about, and hints about who might know when nobody is named](docs/clean-up.webp)

Azure can't tell why something is kept, so ask before removing it. **Clean-up**, at the top of Costs, keeps track of that.

1. **Write.** RuneCloud drafts one message to each owner: what looks unused, where it is, why, and what it costs a month.
   Change it as you like, and open it in your own mail program or copy it. RuneCloud sends nothing. Tell it when it's gone out.
2. **Wait.** After two weeks without an answer it goes to the top of the list, with a reminder ready to send.
3. **Note the answer.** It can go, keep it for 3 months or a year, or it isn't theirs. What's kept isn't counted as waste until
   its time is up, and then it comes back.
4. **Remove it, somewhere else.** RuneCloud doesn't. **Copy as a task** lists what can go, who agreed, and what to check
   first: whether Terraform looks after it, what still points at it, and what can't be got back.

Where nobody is named, it gives hints: what the tags say, who changed something there lately, and who was given access right
there. Once something is gone, it says what it used to cost. If RuneCloud can't tell whether it's gone or you've lost access,
it says that instead.

**Clutter that costs nothing** adds network interfaces, security groups, route tables, availability sets and resource groups
with nothing using them. The answers are in the Savings report, and stay on this PC, locked to your Windows account.

### Sizes

![Sizes at Contoso: machines that are too small, ones that could be smaller and what that saves, and ones that hardly do anything](docs/sizes.webp)

**Sizes**, at the top of Costs, asks Azure Monitor how busy each running machine was over the last 30 days, and finds the
cheapest size with enough room for it. Nothing has to be installed on the machines, and nothing is changed.

- It goes by the busiest minute of each hour, leaving out the worst hour in twenty, and by the most memory used, leaving out
  the worst hour in a hundred. You choose how much has to stay free: **Plenty of room** for what people wait on, **Less room**
  for what runs by itself.
- A new size has to take the same disks and network cards, be offered in the same region and zone, keep premium storage and
  accelerated networking, keep the same kind of processor and temporary disk, and not be one that Azure is retiring.
- It also lists machines that are **too small**, and ones that did next to nothing, whose owners are worth asking.
- A machine that was on for less than 7 days is too soon to tell. One whose use couldn't be read is a blind spot. Neither is
  ever called too big. Machines from the Marketplace, in a cluster, or confidential ones are left alone.
- What it saves is at Azure's list prices, without reservations, savings plans or discounts. If you have those, you may save less.
- **Copy the command** gives the Azure CLI command that changes a machine, and the one that changes it back. If Terraform
  looks after the machine, change its size there instead.

It needs Reader or Monitoring Reader on the machines. The Savings report has the same list.

## Repos

Paste the address of a repo on GitHub, GitHub Enterprise or Azure DevOps. RuneCloud shows its latest pipeline runs on the
main branch, which ones are waiting for someone's approval, and the open pull requests with how their checks went.

It never writes to a repo unless you turn on proposing (see Tasks), and it keeps no tokens. GitHub sign-ins belong to the GitHub CLI, which Setup can install, and
Azure DevOps uses your Azure sign-in, so the account has to be from the organization's own tenant.

## Drift

![Drift: settings someone changed by hand with the old and new values, things gone from Azure, and things not in Terraform](docs/drift.webp)

Drift compares what Terraform looks after with what's in Azure:

| | |
|---|---|
| **Changed by hand** | A person changed something Terraform looks after, and it hasn't been put back. You see who, when, how, each setting before and after, and a link to the line of code |
| **Gone from Azure** | Terraform still has it, but it's been deleted |
| **Not in Terraform** | It's in Azure and in no state file. **Write the code** gives you Terraform that takes it over as it is, and **Copy import blocks** only the import part |

For this it needs Terraform's state. It finds the storage account in your code or pipeline files when it's written there.
If it isn't, add the account's name on Repos. You need the Storage Blob Data Reader role on it, and to be on a network it
answers to. If you can't reach it, choose a copy made with `terraform state pull > state.json`. State can hold secrets, so
RuneCloud keeps only each thing's address and ID, and you should delete the copy when you're done. State in HCP Terraform or
in another cloud can't be read directly, but a copy can.

What it can't see is listed as a blind spot. "Changed by hand" goes by Azure's change history, which lasts 14 days, plus what
RuneCloud has read before. To compare every setting instead, run `terraform plan -refresh-only -out=drift.tfplan` and open
the file in Plan.

### Taking things over

![Taking over a resource group: what's in it, the repo it goes to, and the code Terraform wrote with a plan that changes nothing](docs/take-over.webp)

**Write the code** on a resource group starts it. Untick what shouldn't come along, and choose a repo and folder if you have
one. Terraform then reads each thing from Azure on this PC and writes a first version. That version usually fails its own
checks, so RuneCloud cleans it up and has Terraform compare it with Azure again, until nothing would change.

| | |
|---|---|
| **What comes along** | Up to 60 things at once, with the subnets, peerings, attached disks and links between them. A machine's system disk stays part of the machine |
| **Guard** | On by default. It puts `prevent_destroy` on each thing, so a plan that would delete one fails |
| **Left out** | What Terraform couldn't read or write, each with the reason. Often that's a missing right: Terraform needs more than Reader for a few things, like the keys of a storage account |
| **Would still change** | If a setting can't be made to match, you see it, with the value now and the value after |
| **Passwords** | Azure doesn't give them back. The code gets a variable that's never used, and Terraform is told to ignore it |
| **Plan it with your state** | A plan next to everything else in the folder. This is optional |
| **Propose it** | A draft pull request with the code and how it was checked. You see it in full before it's opened |

Nothing in Azure changes until someone merges the pull request and applies it. Without a repo you can copy the code. It uses
the same provider version as the folder's lock file, or version 4 if there is none. If RuneCloud couldn't read all your state files, it
says so here and in the pull request, because two states looking after one thing undo each other.

## Plan

Open a saved plan, or drop one on the window. `terraform plan -out=plan.tfplan` makes one, and so does `tofu`. The output of `terraform show -json plan.tfplan` works without Terraform.

You get what's destroyed or replaced first, with the setting that forces it, then everything else. Changes that only touch
tags are folded away. **Copy the change record** gives you text for a ticket. It also says what the plan does to the monthly bill, from Azure's public price list. That covers virtual machines, disks,
public addresses, app service plans, firewalls, Bastion, NAT, VPN and application gateways, load balancers, private
endpoints, and Azure SQL databases, elastic pools and managed instances. Anything charged by use, or that it has no price for, is named rather than left out. Only sizes and regions are
sent, without your sign-in.

**Azure SQL** prices include SQL Server's licence unless the plan says you bring your own (`license_type = "BasePrice"`).
Storage is priced for as much as the database may hold, plus the 30% Azure adds for its log. Hyperscale has no licence, and
its storage isn't in the price because it's charged for what it fills. Serverless is charged by the second, so it's named and
not priced. So is a database whose server's region isn't in the plan.

Values Terraform marks as secret, and
settings with names like password or key, are hidden everywhere.

## Tasks

Turns something you've been asked to do into a draft someone can review.

1. **It lists what's assigned to you** in Azure DevOps projects and GitHub repos on the Repos page, and any other board you add.
2. **You pick one, and your model drafts it** (see Ask). It gets the task, its comments, your rules, the Terraform in the repo and, if you like, what's in Azure. You see all of that before it goes. If it needs to know something, it asks.
3. **RuneCloud checks the draft itself.** It won't go on with one that runs programs, fetches things from the internet, spells out a secret, brings in a module or provider from someone it doesn't know, or that Terraform can't read. It points out anything taken out of the code, because Terraform would destroy it. Drafts can only touch Terraform files, templates and notes, never pipelines.
4. **You can make a plan** on this PC. Terraform runs on a copy of the repo that's deleted afterwards, with your Azure sign-in, without locking the state, and applies nothing. The plan is checked against your rules and priced, like any other. Terraform can run code that's already in your repo, as it would in your pipeline.
5. **You can propose it.** This is off until you turn on **Let RuneCloud propose changes**. You see the title, the branch and every word first. Then it makes a branch starting with `runecloud/`, one commit and a draft pull request linked to the task, and can say so on the task. If the main branch has moved since the draft, it stops.

RuneCloud can't merge or approve a pull request. Once it's merged, your pipeline applies it, or you can run it from Changes.

**When Terraform isn't the answer**, like restarting a server, you get a PowerShell or Azure CLI script with a dry run, how to undo it, and what Terraform won't match afterwards. RuneCloud points out anything that deletes, changes access or skips a question. You can paste it into Cloud Shell, or read it over and run a PowerShell one from Changes.

**The change log** keeps what was proposed, what the plan said, who approved it and how it ended, and copies as a table.

Tasks and comments can be written by anyone, so the model is told to treat them as a record. Read the draft all the same.

You need permission to view work items, and to contribute to the repo and its pull requests if you propose. GitHub only allows draft pull requests on some plans. If yours doesn't, RuneCloud says so rather than open an ordinary one.

## New workload

![A new workload copied from a request in the repo, with the name, environment and addresses swapped, and what to check](docs/start.webp)

Under Change, or Ctrl+Shift+N. Say what it's called, what it's for and where it runs. RuneCloud finds addresses that fit your
address plan, writes the code and opens a draft pull request. Nothing is made until your pipeline makes it.

- **From scratch** is plain Terraform: a resource group, a network with a security group on every subnet, a connection to your hub,
  tags and a budget. Names go by your rules.
- **Like one you have** copies something in your repo: a request in YAML, JSON or tfvars, or a folder with Terraform. The old one's
  name, environment, region, subscription and addresses are swapped for the new one's, and every swap is listed. You can add more.

Mail addresses are never changed. Owners, cost centres and budgets are pointed out, because the copy still has the old one's. If the
copy would use the same Terraform state as the old one, or its addresses don't fit, it can't be proposed until that's fixed.

Once the pull request is open, the addresses are held, so the next one doesn't get them.

## Changes

![A change waiting for approval: one thing destroyed, one changed and two created, with every setting shown](docs/change-plan.webp)

Carries out a Terraform change, a script, a move or a change to who has access, with nothing hidden. Off until you turn on **Let RuneCloud run changes**. Ctrl+R opens it.

1. **Plan.** RuneCloud plans what's on a repo's main branch. It never runs a draft. Nothing changes yet.
2. **Read.** You see everything that would happen, with what's destroyed first, what it costs, what your rules say, and how to undo it.
3. **Approve.** That approves this plan and nothing else. If something is destroyed, access changes, or it's production, you type its name. An approval lasts a day.
4. **Run.** RuneCloud plans again first. If the code, the state or Azure has changed so that anything would be different, it stops and changes nothing. Otherwise it applies the plan with your sign-in, showing each step.
5. **Check.** It plans once more, to show whether Azure now matches the code, and says what was done, what wasn't and why.

![A change being applied, one step at a time, with a Stop button](docs/change-running.webp)

**Stopping** lets Terraform finish what it's on. It's never killed, because that loses track of what was made. RuneCloud stays open until it's done.

**It won't run** if a pipeline already applies the repo (you can say it doesn't cover that folder), if the code has nowhere to keep its state, if it couldn't read all the code, or if the audit log can't be written. If your rules say stop, you have to write down why it should go ahead. A model can't approve or run anything.

**Undoing isn't guaranteed.** Reverting the code makes a destroyed thing again, but not what was in it. Check the backup first.

### Scripts

A PowerShell script drafted in Tasks goes through the same steps. **Read it over and run it here** takes it to Changes.

![A script that restarted a machine: each step done, what it said, and nothing else different](docs/script.webp)

- **PowerShell itself says what's in the script.** RuneCloud won't run one that signs in or switches subscription, reads out keys, calls the internet, writes files, starts other programs, or runs something whose name isn't written out. You still can, in the terminal.
- **The dry run** is only done if every command in it can only look.
- **What the script names is read before and after.** If any of it has changed since you approved, nothing runs. Afterwards you see which settings are different.
- **It goes one step at a time** and stops at the first that fails. Stop lets the step it's on finish.
- If the script names nothing in the inventory, RuneCloud says so, because it can't show what changed.
- Bash scripts can't be run here. With "Ask for a second person" on, no script can, because there's no pull request for someone to approve.

Azure PowerShell has a sign-in of its own. RuneCloud checks that it's the same person before it runs anything.

### Production

![A production change request, with the plan and the way back filled in by RuneCloud](docs/change-request.webp)

A change is production if a subscription it touches has a name like production, or is one RuneCloud can't see. You can also say it is, but not that it isn't. It then needs a change request:

- RuneCloud fills in what it can from the plan, and you write the rest: why, who it affects, the window, the test and the way back.
- **Save as Word** makes a document for the change board. **Save for ServiceNow** makes a CSV with one row under ServiceNow's own field names, for an import set. Whoever looks after ServiceNow may need to set that import up once. Other tools can map the same columns.
- The board decides in its own tool. You put in the change number and say it was approved. RuneCloud can't check that for you, and writes down that you said so.
- It runs only inside the window, and only if the plan is still the one the board saw. Afterwards you can copy a closing note for the ticket.

### For a company

You can ask for a second person, so only code whose pull request someone else approved can run. An administrator can also set these for everyone, under `HKLM\Software\Policies\Rune Systems\RuneCloud`, as DWORD values of 1. They can only make RuneCloud stricter.

| Value | What it does |
|---|---|
| `ReadOnly` | Nothing can be proposed or run |
| `SecondPerson` | Someone else has to have approved the pull request |
| `NoUpdateCheck` | RuneCloud doesn't ask GitHub whether there's a newer version |

They guide people who use RuneCloud. What an account can do in Azure is still up to its roles there.

## Move

Pick some resource groups and where they're going. RuneCloud works out:

- what can move and what can't, from Microsoft's own list
- what has to come along, because Azure won't move joined things apart
- what to do first: peerings, backups, encryption, locks, services to switch on, limits to raise
- access that was given on single things, which doesn't come along
- what elsewhere points at these by an ID that will change
- the steps that keep Terraform from making everything again

**Ask Azure if it would work** sends the move to Azure's own check, which changes nothing and has the last word. It needs an existing resource group to land in, and permission to move things in both places.

![Azure has checked a move of a resource group with two key vaults in it, and says it would work](docs/move.webp)

**Read it over and move it** takes a move Azure agreed to over to Changes, where it goes through the same steps as any other change:

- Right before moving, RuneCloud checks that the same things are still there and asks Azure again. If anything is different, nothing moves.
- Azure does the moving. Everything keeps running, and nobody can change anything in either resource group until it's done, which can take up to four hours.
- **Azure can't stop a move once it has begun**, and carries on if you close RuneCloud or turn the PC off. Stop only keeps RuneCloud from starting on the next resource group.
- Afterwards RuneCloud reads both places and says where each thing ended up. Azure can leave some behind. If it lost sight of the move, **See where everything is** looks again.
- If Terraform looks after any of it, you say you've paused its pipeline first, and get the steps to put its state right after.

It doesn't take off locks, register services, undo peerings or give access again. It tells you which of those there are to do.

**Backups** lists every virtual machine and storage account, and whether Azure Backup looks after it. It can't see other backup products, or vaults you can't read.

### Another tenant

![Two machines on their way to another tenant: one runs there already, the other is copied and ready to go over](docs/across.webp)

Azure can't move anything from one tenant to another. **Another tenant** takes virtual machines there by copying their disks.
It needs no agents, no appliance and no network between the two, only a sign-in for each that can make disks and machines.

1. **Pick what goes and where.** RuneCloud lists the subscriptions the Azure CLI can get into, in every tenant you're signed in
   to. **Sign in to another tenant** adds one, and leaves the Azure CLI on the subscription it was on.
2. **Try it out first**, if you like. That makes a second machine there from a copy. The real one isn't touched.
3. **Copy it.** RuneCloud makes snapshots, and Azure copies them to new disks in the other tenant. The machine keeps running.
   Only the parts with something in them are copied. If it stops halfway, it goes on from there.
4. **Take it over**, within two weeks. What changed is copied while the machine runs. Then it's switched off, the last bit is
   copied, and the new one starts. If the new one can't be made, the old one is switched on again.
5. **Clear up.** RuneCloud only deletes what it made for this and still carries its tag. The old machine stays, switched off.

Each step is a change of its own, that you read and approve under Changes.

The data goes from Azure to Azure, never through your PC, but the PC has to stay on to say what to copy. While it copies, Azure
keeps secret addresses open that can read the snapshots and write the new disks. RuneCloud never writes those in its logs, and
closes them when it's done.

It doesn't take addresses, load balancers, firewall rules, extensions, backups, access or managed identities along, and says which
of those each machine has. The new machine starts without Trusted Launch. It turns away machines with Azure Disk Encryption, shared
disks, Ultra or Premium SSD v2 disks, confidential machines, and ones from the marketplace with their maker's own terms.

When a whole subscription goes, handing the subscription itself over is usually better, and RuneCloud links to Microsoft's steps.
So far this has only been tried on a made-up Azure, so begin with a trial of a machine that doesn't matter.

### Recovery

![If canadacentral went down: what only Microsoft could switch over, what can be restored, and why](docs/recovery.webp)

Pick a region to see what losing it would mean for each thing in it:

| | |
|---|---|
| **No copy anywhere else** | Out of reach until the region is back |
| **There's a copy, but it isn't yours to start** | Key vaults, and backups in a vault without cross-region restore. Microsoft decides when |
| **Can't tell** | A setting couldn't be read, or RuneCloud doesn't know how that kind is copied |
| **Can be restored somewhere else** | A backup or a copy in another region, that you can start yourself |
| **Has a copy ready to take over** | Site Recovery, or a database that already runs elsewhere |
| **Would have to be built again** | Networks, apps and other things that hold settings and not data, and how many of them are in Terraform |

It goes by settings. A copy only helps if its network, names and sign-ins are ready there too, and only a test shows that. For
machines in Site Recovery it says when they were last tested. It doesn't check object replication, failover groups, copies made
by other products, or whether there'd be room in the other region, which **Room** can tell you. You need Reader on your vaults.
The regions that are paired come from Microsoft's list.

### Zones

![Zones at Contoso: what Microsoft promises each resource group, and what may stop if one datacentre does](docs/zones.webp)

A region is a few separate datacentres, called zones. Losing one of them happens more often than losing a region. **Zones** shows:

- **What may stop if one datacentre does**, why, and what would help: machines, databases, storage accounts, app service
  plans, clusters, firewalls, gateways, load balancers and more. Two machines count as a pair when their names only differ by
  the number at the end and they're in different zones, which only helps if they do the same work.
- **What comes with no promise from Microsoft**, such as the Free tier of Kubernetes.
- **What Microsoft promises each workload**, if it needs everything in it, and how long that lets it be down in a year. A
  workload is a resource group, or the value of a tag that names one.
- Things in a region that has no zones are kept apart, because only another region helps them.

The shares are from Microsoft's documentation in December 2026, and where sources differ, the lower one is used. Check the
service level agreement itself before you promise anything to anyone. Your own software isn't in them, and neither are things in other places that a workload needs, like a
shared firewall. It goes by settings. The Recovery check report has all of this too.

### Room

**Room** compares a subscription's limits in a region with the machines you want there, and says which sizes you can't have.

What can move comes from [Azure resource types for move operations](https://learn.microsoft.com/azure/azure-resource-manager/management/move-support-resources) by Microsoft, used under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) and turned into a list.

## Migrate

![34 of Contoso's VMware machines, what they'd cost in Azure, and what's in the way of them](docs/migrate.webp)

Ctrl+Shift+M. Plans a move from VMware to Azure. Read vCenter, or open an RVTools export (`.xlsx`), add months of use from Aria Operations if you have it, and RuneCloud says:

- **What's in the way.** Shared and raw disks, 32-bit and unsupported systems, disks that are too big, USB keys, names Azure
  won't take, and more, each with what to do about it. It goes by
  [Microsoft's limits](https://learn.microsoft.com/azure/migrate/migrate-support-matrix-vmware-migration) for migrating
  without agents, and by when each system's maker stops supporting it.
- **The size and the price.** The smallest Azure size with as many cores and as much memory as now, or one that goes by how
  busy each machine has been, and the public price for the region you pick, with or without your own Windows licences.
- **Ways to pay.** What the plan comes to as you go, and with one- or three-year reservations or savings plans: how much less a
  month, and how much you'd be signing up for. Paying ahead covers the machine, not Windows or its disks.
- **Whether there's room.** Pick a subscription, and RuneCloud asks Azure what's left of its limits in that region, for all of it
  and wave by wave. **Copy what to ask for** gives the text for a quota request. It only needs the Reader role.
- **A first go at the order.** Small, simple groups first, with machines whose names start alike kept together, and how long
  each wave takes to copy. Move machines between waves, or leave them out. Domain controllers get no wave, because it's
  better to make new ones in Azure.

Reading again, or opening a newer export of the same machines, keeps what you decided. For other hypervisors, a CSV works too: it needs a name, cores and
memory, and does better with an operating system and disk size.

![Ways to pay for a migration: what it comes to as you go, and with reservations or savings plans](docs/migrate-paying.webp)

### Reading vCenter

RuneCloud only reads. Give it an account with VMware's own **Read-only** role, on the vCenter itself and passed down to
everything in it. One ESXi host works too. Accounts that sign in through another service, like Entra, don't.

- **The certificate.** vCenter often makes its own, which Windows doesn't trust. RuneCloud then shows its fingerprint and sends
  nothing until you say it's the right one. If it ever changes, you're asked again.
- **The password.** It's only kept if you tick **Remember the password on this PC**, locked to your Windows account. It never
  goes into a log. **Forget all of it** removes it.
- **A wrong password** is tried once and never again by itself, so the account doesn't get locked.
- **What it couldn't read** is said on the page and in the report.

**Sizing by how busy they've been** takes what each machine used for 95% of the last month, or of the last day if that was more,
and adds 30%. Those are averages, over two hours for the month and five minutes for the day, so short peaks don't show. A machine
never gets less than half the memory it has, because VMware only counts memory that was touched lately. An export doesn't have
these figures, and neither does a single ESXi host. Aria Operations can add them.

### Adding what Aria Operations knows

![A machine that fits a smaller size, with a warning that it used all its cores at month end](docs/migrate-aria.webp)

vCenter keeps a month of how busy machines have been. VMware Aria Operations (vRealize Operations before, VCF Operations since)
keeps about half a year in detail unless someone changed that, so it has month and quarter ends too. **Add from Aria Operations** puts
its figures into the plan you have, whether that came from vCenter or an export.

- **The account** needs Aria's own **ReadOnly** role, for all objects. If it's a company account, say where it signs in from: that's
  the name in the list on Aria's sign-in page. The certificate and the password work as they do for vCenter.
- **What it takes** is the busiest five minutes of every hour, for up to 180 days, and what covers 95% of those.
- **Busy days.** If a smaller size couldn't carry a machine's busiest hour, the plan says so, with the day it was.
- **Only what's certain.** Machines are matched by name and by vCenter's own number for them. One that Aria has twice, or that looks
  like another machine, keeps what it had, and the page says how many there were.

**What it can't know:** which machines depend on each other, and what's inside them, like BitLocker or dynamic disks. Prices
leave out backups, traffic, networks and any discount you have. Room in your limits isn't a promise either: Azure can run out of a
size on the day.

Machine names stay on your PC. Only sizes, disks and the region go out, to Azure's public price list. The plan is locked to your
Windows account, and **Delete this plan** removes it. Planning changes nothing in VMware or Azure.

**Hyper-V** works too. Name a few hosts, one node of a cluster, or a Virtual Machine Manager server. RuneCloud asks through
PowerShell remoting, as you or as another account, with [a script that only looks](src/hyperv.ps1). You get the same plan:
what's in the way, sizes, costs and waves. Hosts you may not read, nodes that are down and disks that couldn't be opened are
listed, not skipped. Hyper-V doesn't keep how busy machines have been, so they're sized by what they have now. RuneCloud
doesn't carry out Hyper-V moves yet.

### Moving them

![Machines on their way to Azure, with the next step picked for two of them](docs/haul.webp)

**Move them** brings the machines over with Microsoft's own migration service (Azure Migrate, which newer pages call Azure
Catalyst). RuneCloud finds it in your vaults and plans one step at a time:

1. **Start copying** a wave to the network and resource group you pick. The machines keep running.
2. **Test** a copy in Azure, in a network that's joined to nothing.
3. **Clean up the test.**
4. **Cut over.** The old machine is shut down in vCenter, the last of its data is copied, and the new one starts.
5. **Finish**, which throws the copies away. The old machine stays in vCenter, switched off.

Each step is a change of its own under **Changes**, with a change request to export and its own approval. Nothing is shut down
because an earlier step was approved. If a machine changed after you approved, the approval lapses. Where each one has got to is
read from Azure, so you can close RuneCloud and look again later.

While machines are on their way, that page shows how far each copy is, when it last caught up, what the service did, and
whether the appliance is connected. It looks again every minute. **Pause**, **Resume** and **Copy again from scratch** happen
right away, after a yes, because they don't touch the machine itself.

### Getting ready

![The eight steps before the first machine can be copied, with the first one open](docs/ready.webp)

**Setup**, then **Get ready to migrate**, goes through what has to be there first and shows what's done:

| Step | Who does it |
| --- | --- |
| Make a migration project | RuneCloud, as a change you approve |
| Make an account in vCenter for the appliance | Your VMware admin. There's a list of the rights it needs, and a PowerCLI script |
| Get the project key | You, in the Azure portal. Microsoft doesn't give it out anywhere else |
| Fetch the appliance | RuneCloud. It checks the file against the sum on Microsoft's page, and doesn't use one that's different |
| Put it in vCenter | RuneCloud, as a change you approve, or your VMware admin |
| Set it up on its own page | You: signing in to Azure, VMware's disk toolkit, and the account |
| Let it find your machines | It does this by itself |
| Set it up to copy | RuneCloud, as a change you approve: storage, access to it, a policy, and the region |

Putting the appliance in vCenter is the only thing RuneCloud ever changes in VMware. It makes one new machine. The sign-in for
that is separate from the one that reads, and it's forgotten when RuneCloud closes. This PC has to be able to reach the ESXi
host on port 443, not only vCenter.

**Try the whole way with one machine that doesn't matter.** The Azure and VMware parts have only been
tested against made-up data so far.

## Exit

![Emptying two subscriptions: how a resource group goes, what in it can't move, and what else ties you there](docs/exit.webp)

Under Migrate, or Ctrl+Shift+E. For leaving a provider (CSP), or emptying any subscription. Pick the subscriptions, and say for each
resource group whether it's moved, built again or taken away, in which wave, and where it goes. Pick several to decide on them at
once. RuneCloud says what in a group can't move. **Work out the move** takes one to Within Azure.

Each time RuneCloud reads Azure, it counts what's left. A group is done when it's empty or gone, and only if the subscription could be
read. If it couldn't, that's **Can't tell**, and never progress. After a week or more it shows when you'd be done at the pace of the
last month.

**What else ties you there** lists what it found that needs its own ending, like Marketplace purchases, Azure DevOps and Power
Platform billing, capacities, backups, the provider's access and things elsewhere that point in. It also lists what Azure doesn't show,
like reservations, which Microsoft doesn't transfer from a provider to an agreement of your own.

## Reports

![The monthly summary: what it cost, where the month is heading, and what needs attention, with an opening written above it](docs/report.webp)

Ctrl+E. Twenty reports, each written for the person who'll read it. Save one as Word, or as a web page that opens offline and
prints. RuneCloud sends nothing to anyone.

| Report | For | What's in it |
|---|---|---|
| **Weekly status** | Your manager, each week | What needs attention, what's new and gone and who did it, what it cost against the week before, and what has a date in the next weeks |
| **Landing zone readiness** | Whoever decides if workloads can go in | What's in place, what isn't, and what nobody can tell yet |
| **Retirements ahead** | Whoever plans the work | What Microsoft is ending, when, and what of yours is on it |
| **Cost by business unit** | Finance, and each part of the business | This month and last by the tag that says who pays, and what nobody is named for |
| **Resources with no owner** | Whoever can say whose they are | Each group with things nobody has, what it costs, and who changed it last |
| **Who can talk to what** | Security, and whoever writes firewall rules | Which networks reach which, on five common ports, and what the internet and your offices reach |
| **Monthly summary** | The people you report to | What it cost and where the month is heading, what needs attention and what to do about it, and what's different since the month began |
| **Savings** | Whoever pays, and each owner | What nothing seems to use, by owner, what it costs a month, and machines that are too big |
| **Audit pack** | Auditors and security | Changes RuneCloud carried out and who approved them, changes made by hand, what's open to the internet, what Defender found, secrets that end, machines without a backup, and the audit log |
| **Compliance scorecard** | Auditors, and whoever answers for security | How you stand on each standard and how that was up to three months ago, what's wrong, what's excused, by whom and until when, and what still needs a person |
| **Change record** | The change board, afterwards | What was approved, what happened to each thing, and what the check afterwards found |
| **Move readiness** | The people whose things move | Whether it would work, what to do first, and who to tell |
| **Access review** | Whoever approves access, and auditors | What stands out, and everyone's access with room to decide and sign |
| **Recovery check** | Whoever plans for an outage | For each region, what has a copy elsewhere, what doesn't, and what would have to be built again |
| **Exit progress** | Whoever waits for a subscription to be empty | What's done and what's left, how each part goes, what's in the way, and what else has to be settled |
| **Migration plan** | Whoever decides on a move from VMware | What's in the way, the order, and the Azure size and price of every machine |
| **Network design** | Whoever approves and builds it | The picture now and after, what's in the way, the order, what it costs, and how each hub routes now |
| **Firewall clean-up** | Whoever looks after the firewall | Which rules can go, need a look or are too wide, what was decided, and how a new firewall compares |
| **Cutover pack** | The change board, before a switch | The steps and where each stands, what has to keep working, how to go back, and how the hub routed before |
| **Network as-built** | Whoever looks after the network next | The map, and every network, subnet, route, firewall and rule |

Every report about Azure ends with **what it doesn't show**: each place RuneCloud couldn't read, and whether someone has
looked into it. If costs or backups couldn't be read, it says that, and not that there are none. The audit pack isn't a
review of who has access.

You can write an opening, or have your model draft one. You see exactly what goes to it first. The figures in the report
come from RuneCloud, never from a model, and a number in the opening that isn't in the report is pointed out.

The summary of a month compares the snapshots nearest its start and end, so it needs RuneCloud to have been used in that
month.
The weekly status compares now with the snapshot nearest a week ago.

## Terminal

Off until you turn it on in Settings. Ctrl+` opens and hides it, and what's running carries on while it's hidden. It opens PowerShell 7 if it's here, Windows PowerShell or Command Prompt.

What you run there can change Azure, with whatever access you have. It's an ordinary shell. RuneCloud adds:

- **Where you are**, always on show: the subscription the Azure CLI is set to, and the one Azure PowerShell is on once you've used it. A name with "prod" or "live" in it turns the terminal red. **Switch** points the Azure CLI at another one, for everything on this PC that uses it.
- **Commands on the prompt.** Right-click something in the inventory for ones that only look, or put a script that Tasks drafted there. RuneCloud clears the line, puts the text there, and stops. It never presses Enter. Control characters are taken out first, so text can't run itself, and Command Prompt is refused anything longer than one line because it would run each line as it arrived.
- **A note in the audit log** of what was put there, and which subscription it was for. What you type is never noted.

A model can't type in it. Ctrl+C copies what's marked, or stops what's running. The right button copies or pastes, like Windows' own console. Programs in the terminal can't read the clipboard.

Setup can also get PowerShell 7 and Microsoft's Azure modules. Azure PowerShell keeps its own sign-in, apart from the Azure CLI's.

The terminal itself is [alacritty_terminal](https://github.com/alacritty/alacritty), under the Apache License 2.0.

## Ask

Bring your own model and ask it about the open plan, costs, drift, blind spots, inventory or Microsoft's notices. It's off until you choose one.

| Model | How it connects |
|---|---|
| **Microsoft Foundry** | Claude or OpenAI-style models in your own resource. RuneCloud lists the ones you have. It uses your Azure sign-in, so there's no key to keep, and you need the Foundry User role on the resource. A resource with only a private endpoint works from a network that can reach it. |
| **Claude, OpenAI, Grok, OpenRouter** | Your own account and key |
| **Another, or on this PC** | Anything that speaks OpenAI's chat format, like Ollama or LM Studio. Outside your own network it has to be https. |

- **You see it first.** Anything RuneCloud adds to a question is shown in full, and waits for you to choose **Send it**. A follow-up with nothing added goes as you typed it, along with the chat so far.
- **Secrets are left out.** Settings Terraform or Azure marks as secret, ones with names like password or key, and long strings that look like keys are taken out. A secret in an ordinary field with an ordinary look could still get through, so do look.
- **Names can be swapped.** People, resources, subscriptions, IDs and single addresses go out as stand-ins like `vault-3`, and are put back in the answer. Address ranges, tags, Terraform addresses and other settings go as they are. This is on to begin with for everything but Foundry.
- **It only explains.** The model has no tools and can't reach Azure. Nothing it says changes a flag or decides whether a plan passes, and `runecloud-check` doesn't use it.
- **What it reads can't give it orders, as far as that's possible.** Names and tags in Azure can be written by anyone, so the model is told to treat them as a record. Links and pictures in answers don't open.
- **Chats aren't kept.** They're gone when RuneCloud closes. Whoever runs the model may keep their own record.

## Your rules

Without any, RuneCloud flags ports other than 80 and 443 opened to the internet, public endpoints, and data that would be
lost. To add your own, choose **Start a new one** in Settings, or put a `rules.json` beside the program. Everything in it is
optional:

```json
{
  "name": "Contoso rules",
  "inbound_ports": [443],
  "regions": ["canadacentral", "canadaeast"],
  "address_space": ["10.20.0.0/16", "10.21.0.0/16"],
  "address_plan": [
    { "range": "10.20.0.0/17", "for": "prod", "region": "canadacentral", "mirror": "10.20.128.0/17", "pair": "10.21.0.0/17" },
    { "range": "10.21.0.0/17", "for": "nonprod", "region": "canadacentral" },
    { "range": "10.20.128.0/17", "for": "recovery", "region": "canadaeast" }
  ],
  "names": { "azurerm_resource_group": ["rg-*-dev", "rg-*-prod"] },
  "unit_tag": "business-unit",
  "precious": ["azurerm_storage_account", "azurerm_mssql_database"]
}
```

With `inbound_ports`, only those ports may be opened, whoever they're opened to. `precious` lists the kinds that lose something for good when they're destroyed. Leave it out to use the built-in list. `unit_tag` is the tag that says which part of the business pays. Without it, RuneCloud picks the likeliest one in use. In `address_plan`, `for` is `prod`, `nonprod`, `shared`, `recovery` or `outside`.

## In a pipeline

`runecloud-check` does the same check without a window, on Windows and Linux. It never contacts your Azure.

```yaml
- run: terraform plan -out=plan.tfplan && terraform show -json plan.tfplan > plan.json
- run: ./runecloud-check plan.json --rules rules.json >> "$GITHUB_STEP_SUMMARY"
```

Add `--prices USD`, or your own currency, for the cost. It ends with 1 if something breaks a rule and 2 if the plan couldn't be read. `--strict` also ends with 1 for anything
that couldn't be checked. `plan.json` can hold secrets, so don't keep it as an artifact.

## Logs

Ctrl+L, or Settings. Both are plain text, in `%APPDATA%\Rune Systems\RuneCloud\Logs`.

- **Audit** says what was done, by whom, and how it ended: reading Azure, asking a model, planning a draft, changing a setting, opening a pull request. It isn't cleared. If it can't be written, RuneCloud won't run a change or write to a repo or a task either. Each line carries a mark made from the one before, so a line that was changed, removed or cut off the end shows. That catches tidying up. It doesn't stop someone who sets out to forge it from the same Windows account.
- **Diagnostic** has every question RuneCloud asked, how it was answered, how long it took, and the request ID Microsoft's support asks for. It's kept for 30 days.

Neither holds sign-ins, keys, secret values, what's in a file, or what was said to a model. They do name your resources. **Copy with names hidden** swaps those for stand-ins.

## What it leaves on the PC

The last inventory, who has access if you've read that, a snapshot of each day, the owners you set, what you said about compliance checks, your address plan and what's held in it, subscriptions you're emptying and what you decided, changes you've planned and run, machines on their way to another tenant with the addresses their new disks are written through, costs and repos read, your settings, the blind spots you know about, an AI key if you gave one, the rules of firewalls you've added and any key you chose to keep, what Watch has mentioned, and the change log, in `%APPDATA%\Rune Systems\RuneCloud`, locked to your
Windows account. Sign-ins stay with the Azure CLI and the GitHub CLI, apart from ones you ask it to remember. It asks key vaults for names and dates, never values. The demo keeps its own things in `RuneCloud demo` in your temporary folder. Turning Watch on adds a Start menu shortcut, because Windows only shows notifications from programs that have one.

Free and open source under the GPL v3.
