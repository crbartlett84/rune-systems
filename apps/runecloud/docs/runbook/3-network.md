# 3. The network

[Runbook](README.md) | Before: [2. What's there](2-explore.md) | Next: [4. Security](4-security.md)

Everything here goes by settings RuneCloud has read. It sends no traffic and changes nothing.

## See how it's joined up

![The map: a hub, the networks peered with it, and two offices](../network.webp)

1. **Explore**, **Network**. That's the **Map**.
2. Red and broken lines are down. **Show**, beside **things worth a look**, lists addresses used twice, nearly full subnets and routes that lead nowhere.
3. Choose a network for its subnets and how full they are.

![A network opened, with how much of each subnet is in use](../network-one.webp)

4. **Save the picture**, or **Save for draw.io** to change it. **As-built document** is the whole network in Word.

A network you can't open is on the map too, with what its peering gives away.

## Find out whether something can reach something

![Yes, step by step, through a Palo Alto firewall that was asked and agrees](../reach.webp)

Use it when someone says "I can't connect", or before you open a port.

1. **Can this reach that?**
2. **From** and **To**: a machine, `network/subnet`, an address, or `Internet`. Type a few letters and pick.
3. **TCP**, **UDP** or **Ping**, and the port. **Check**.
4. Read down the steps. The first one with a cross is what stops it.
5. Swap the two with the arrows to check the other way.

| Answer | What to do |
|---|---|
| **Yes, going by the settings** | If it still doesn't work, it's inside the machine: its own firewall, or nothing is listening |
| **No** | The step with the cross names the rule or route to change |
| **Can't tell** | The step with the question mark says what RuneCloud can't see. Often a firewall: [give it the rules](#give-it-a-firewalls-rules) |

**Ask Azure**, below the answer, has Network Watcher check running machines. If the two disagree, go by Azure.

If a network has IPv6 too, pick IPv4 or IPv6 first, because the answers can differ.

![The same question over IPv6: no, because its NAT gateway only takes IPv4](../six.webp)

It follows traffic through Virtual WAN hubs as well.

![One machine to another through a Virtual WAN hub](../hub.webp)

## Give it a firewall's rules

![Firewalls: an Azure Firewall, one without rules, and a Palo Alto with its rules shown](../firewalls.webp)

Azure Firewall and Cloud NGFW with its rules in Azure are read by themselves. A Palo Alto machine isn't Azure's, so give RuneCloud its rules:

1. **Firewalls**. Find the address that says RuneCloud doesn't have its rules.
2. **Open its configuration file**, if someone saved it for you. Or **Connect to it**, with its management address and an API key from an administrator who can only read.
3. **Connect.** The key is gone when RuneCloud closes, unless you choose to keep it.
4. **Show the rules** to check they came in.

If Panorama runs the firewall, connect to the firewall itself. Its saved file leaves Panorama's rules out.

![A Cloud NGFW with its rules in Azure, and another whose rules are kept in Panorama](../ngfw.webp)

## Tidy up a firewall's rules

![Rules: what can go, what isn't used, what to look at and what's too wide](../rules.webp)

1. **Rules**, and pick the firewall.
2. **See which are used** asks the firewall's logs. It can cost a little, and says so first.
3. Go through **Can go**, then **Not used**, **Look at** and **Too wide**. Choose **Take out** or **Keep** on each.
4. **Open as a document** for whoever owns the firewall, or **Copy as a table**.

Ask the owner before taking out something that's only unused. A rule for the end of the year looks the same. If you're moving to a new firewall,
**Show**, under **Moving to a new firewall?**, lists what won't come along by itself.

## Find free addresses

![Addresses: a plan of which block is for what, how full each is, and free ranges](../plan.webp)

1. **Addresses**. The first time, choose **Start from what's in use**, then **Change** each block until it says what it's for.
2. Under **Find addresses that fit the plan**, pick a block and a size, then **Find**.
3. Choose one, say what it's for, and **Hold it**. Nobody else using this copy of RuneCloud is offered it.
4. Tell whoever runs your addresses. Azure doesn't know about what's held.

**Copy for the rules file** gives the plan as text, so a whole team can have the same one. See [your rules](10-settings.md#set-your-own-rules).

## Check private endpoints

![Private endpoints: two that don't work, and zones that some networks can't see](../private.webp)

Use it when something connects to the public address and not the private one.

1. **Private endpoints**. The ones that don't work are first, with why.
2. Under **Names and zones**, the blue line says what would fix each.

It goes by what's set up in Azure. What your own DNS servers pass on can't be told.

## Design a new firewall or way in

![A design for a Virtual WAN hub: now, after, and what to look at first](../design.webp)

1. **Design**. Pick one or more hubs.
2. Pick how offices come in, what checks the traffic, and which traffic goes through it.
3. **Work it out.**
4. Read **What RuneCloud checked** before the picture. **Look at these first** is where it goes wrong if it's skipped.
5. **Open as a document** for whoever approves it. What the makers charge isn't in the price.

## Build it

![A build: how it routes now is saved, what has to keep working, and the next step](../build.webp)

**You need:** the repo with your network's Terraform, added under [Repos](7-change.md#add-a-repo), and **Let RuneCloud propose changes** on.

1. In the design, **Build it**.
2. Say where the firewall's rules live, and pick the repo and folder.
3. **How it routes now**: **Save it**, then **Save a copy** somewhere safe. Azure keeps no copy once routing intent is on.
4. **What has to keep working**: **Suggest some**, and **Add one** for everything that would get you called at night.
5. Open the next step. Read the code. **Make a plan** if you like, then **See what would be opened**, and **Open the draft pull request**.
6. Once it's merged and applied, **Read Azure again**. Try the tests for real, and say **Works** or **Doesn't** on each.
7. Go on to the next step. If a test would stop, or did, the next step waits.

**To go back**, open the step's **Go back**. It writes the pull request that points the hub at the old firewall. Try the script that puts routes back on a
test hub first, because it has never run on a real one. **Cutover pack** is the document for the change board.
