# 8. Moving things

[Runbook](README.md) | Before: [7. Changing things](7-change.md) | Next: [9. Telling people](9-reports.md)

| To move | Go to |
|---|---|
| Machines from VMware or Hyper-V | [Plan a move to Azure](#plan-a-move-to-azure) |
| Resource groups to another subscription | [Move between subscriptions](#move-between-subscriptions) |
| Machines to another tenant | [Take machines to another tenant](#take-machines-to-another-tenant) |
| Everything out of a subscription, like one bought through a provider | [Empty a subscription](#empty-a-subscription) |

The parts that copy machines have only been tried on made-up systems so far. **Do the whole way with one machine that doesn't matter first.**

## Plan a move to Azure

**You need:** an account with VMware's own **Read-only** role on the vCenter, passed down to everything. Or an RVTools export.

![Signing in to vCenter](../migrate-sign-in.webp)

1. **Migrate**, **Into Azure**, **Read vCenter**. Or **Read Hyper-V**, or **Open an export**.
2. Address, name and password. **Sign in and read.**
3. If Windows doesn't trust its certificate, compare the fingerprint with your VMware admin, then **It's the right one, go on**.

![The plan: 34 machines, what they'd cost, and what's in the way](../migrate.webp)

4. Pick the region, the kind of disk, and whether you own the Windows licences.
5. **What's in the way**: start with **Can't go as it is**, then **Something to do first**.
6. **Add from Aria Operations**, if you have it. vCenter remembers a month, and Aria about half a year, so month ends count too.
7. **Size by how busy they've been** to pay for what's used.

![One machine with its history: a smaller size fits, with a warning about month end](../migrate-aria.webp)

8. **Order**: check the waves with whoever runs the machines. RuneCloud can't see which ones need each other.

![The order: two waves, and the ones with no wave yet](../migrate-waves.webp)

9. **Paying** compares paying as you go with reservations and savings plans. Let machines settle for a month or two before you sign up.

![Ways to pay, and how much you'd be signing up for](../migrate-paying.webp)

10. **Room**: pick the subscription and ask Azure whether its limits allow it. **Copy what to ask for** is the text for a quota request. Do this weeks ahead.
11. **Migration plan** makes the report for whoever decides.

Reading again later keeps what you decided.

### Get ready to migrate

![The eight steps before the first machine can be copied](../ready.webp)

1. **Get ready to migrate**, from Into Azure or Setup.
2. Work down the steps. The first that isn't done is the next one to do. Each says who does it and what they need.
3. Steps that RuneCloud does are changes you approve, under **Changes**.
4. Step 3, the project key, only comes from the Azure portal. Step 6 is on the appliance's own page.

### Move the machines

![Machines on their way, with one picked and its next step](../haul.webp)

1. In the plan, **Move them**, then **Look for it** to find Microsoft's migration service.
2. Pick a wave, the network and the resource group. **Plan the copy**. Approve and run it. The machines keep running.
3. When one is copied, pick it and plan a **test**. It starts in a network that's joined to nothing. Sign in to it and check it works.
4. Plan the **clean-up** of the test.
5. Agree on a time. Plan the **cut over**. The old machine is shut down, the last of it is copied, and the new one starts.
6. Check it for real. Then plan to **finish**, which throws the copies away. The old machine stays in vCenter, switched off.

**To go back** after a cut over, switch off the new one and start the old one in vCenter. What was written to the new one in between stays there.

## Move between subscriptions

![A move of one resource group, which Azure has checked and says would work](../move.webp)

**You need:** permission to move things in both places, and a resource group to land in.

1. **Migrate**, **Within Azure**. Pick what's moving, and where to.
2. Read what can't move, what has to come along, and **Before you start**.
3. **Ask Azure if it would work.** That changes nothing, and has the last word.
4. If Terraform looks after any of it, pause its pipeline.
5. **Read it over and move it**, approve it under **Changes**, and run it.

![The move, waiting for approval](../move-change.webp)

Everything keeps running, but nobody can change anything in either resource group until it's done, up to four hours. **Azure can't stop a move once it
has begun.** Afterwards, give access again where it was given on single things, and put Terraform's state right. RuneCloud lists both.

## Take machines to another tenant

![Picking where they go and which machines](../across-pick.webp)

**You need:** a sign-in in each tenant that can make disks and machines, and a network over there.

1. **Within Azure**, **Another tenant**, **See where I can go**. **Sign in to another tenant** adds one.
2. Pick the subscription, network, subnet and resource group over there, and the machines.
3. **Try it out first** makes a second machine from a copy. Do that once.
4. **Copy it, to go over.** The machine keeps running. Approve and run it, and keep the PC on.
5. Within two weeks, pick it and plan to **take it over**. It's switched off while the last bit is copied.
6. Check it. Then **clear up**. The old machine stays, switched off.

Addresses, load balancers, firewall rules, backups, access and managed identities don't come along. Each machine's list says what it has.
If a whole subscription goes, handing it over is usually better. RuneCloud links to Microsoft's steps.

## Check backups

![Backups: 3 of 26 machines, and the ones with none](../backups.webp)

1. **Within Azure**, **Backups**.
2. Go through **No backup**. Give each one a backup, or agree with its owner that it doesn't need one.

It can't see other backup products, or vaults you can't read.

## See what losing a region would do

![If canadacentral went down: what has no copy anywhere else](../recovery.webp)

1. **Within Azure**, **Recovery**. Pick the region.
2. **No copy anywhere else** is the list to talk about. Then **There's a copy, but it isn't yours to start**: Microsoft decides when.
3. **Recovery report** is for whoever plans for an outage.

It goes by settings. Only a test shows that it works.

## See what losing one datacentre would do

![Zones: what Microsoft promises each resource group, and what may stop](../zones.webp)

1. **Within Azure**, **Zones**.
2. **What Microsoft promises each workload**: pick the tag that names your workloads, if you have one.
3. Under **May stop if one datacentre does**, each line says what would help.

Check the service level agreement itself before you promise anything to anyone.

## See whether there's room

![Room: a subscription, a region, and the machines to make room for](../room.webp)

1. **Within Azure**, **Room**. Pick the subscription and region.
2. Type what you want, like `3 Standard_D4s_v5`. **Ask Azure.**

It says what's left of the limits, and which sizes you can't have there.

## Empty a subscription

![Exit: a resource group that moves in wave 1, what in it can't, and what else ties you there](../exit.webp)

1. **Migrate**, **Exit**. Pick the subscriptions, and set the date in **Done by**.
2. For each resource group: **Move it**, **Build it again** or **Take it away**, which wave, and where to.
3. **Work out the move** takes one to Within Azure.
4. **What else ties you there**: settle each one and mark it **Settled**. Reservations, Marketplace purchases and the provider's own access are easy to miss.
5. **Read Azure again** now and then. After a week or more it says whether you'll make the date.
6. **Progress report** is for whoever's waiting.
