# 4. Security

[Runbook](README.md) | Before: [3. The network](3-network.md) | Next: [5. Costs](5-costs.md)

## Decide what to fix first

![Findings, in order, with one opened to show which machines and why](../security.webp)

1. **Security**, **Findings**. RuneCloud reads them after each inventory.
2. Start with **First**. That's an attack that may be going on, a way in, or something serious the internet can reach.
3. Open one. Each resource says whether the internet gets to it. The blue line is what to do.
4. **Show it** opens the resource.
5. **Copy as a table** to hand it over, or **Audit pack** for a document.

If something under **First** looks like an attack, don't wait for a report. Tell whoever handles incidents.

### Check that someone is looking

![What's protected: which Defender plans are on for each subscription](../protected.webp)

**What's protected** shows which Defender plans are on. A subscription with no findings and no plan isn't safe. Nobody is looking.

## Get ready for an audit

![Compliance: the standards side by side, and one subscription being excused from a check](../compliance.webp)

1. **Security**, **Compliance**, **See how it stands**. It takes a few minutes.
2. Pick a standard at the top. CIS and the landing zone are checked by RuneCloud. The rest is Defender's own answer.
3. **Not met**: open a check to see which resources, and fix them or excuse them.
4. **Check by hand**: it says where to look. Write down what you found.
5. **Can't tell**: something couldn't be read. **See what's missing** says what.
6. **Scorecard** makes the report for the auditor.

**To excuse something:** open the check, **Excuse it** beside the resource, give a reason and how long, then **Excuse it**. A year is the most. Two weeks
before it ends it's on Home, and after that it counts again.

Keep CIS's own document next to this. The numbers are theirs, and the words are RuneCloud's.

### Check whether workloads can go in

![The landing zone check: what everything stands on, and what isn't in place](../ground.webp)

**Landing zone**, at the top of Compliance, has thirty checks of what everything stands on. **Readiness report** is for whoever decides. If your design differs
on purpose, excuse the check and say so.

## Review who has access

![Access: what's worth a look, the worst first](../access.webp)

**You need:** Reader in Azure and Directory Readers in Entra.

1. **Security**, **Access**, **Read who has access**.
2. **Worth a look** is what stands out. Open each one.
3. **People and apps** shows everything one person has, and through which group. **By place** shows everyone who reaches a subscription.

![People and apps, with one person opened: two roles, in two places](../access-who.webp)

4. **Review document** makes a Word file with room to decide on each line and sign. Send each part to whoever owns it.

### Take access away

![A change that takes a role away, with what losing it means](../take-away.webp)

**You need:** **Let RuneCloud run changes** on, and a role that can take access away, like User Access Administrator.

1. **Pick** the role, in any of the three lists. Pick more if you like.
2. **Review taking it away.** It goes to **Changes**.
3. Read **What to look at**: when they last used it, whether an app runs on it, and whether they can still do the same another way.
4. In production, fill in the [change request](7-change.md#change-something-in-production).
5. Approve it, then **Run it now**.

Every role is read again right before. If one changed, nothing happens. Azure can take ten minutes to stop letting someone in.

**To undo it**, open the finished change and choose **Give it back**. That's approved like any other.

PIM's own roles are changed in PIM, and who's in a group is changed in Entra.
