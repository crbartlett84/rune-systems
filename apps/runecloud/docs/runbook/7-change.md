# 7. Changing things

[Runbook](README.md) | Before: [6. Watching](6-watch.md) | Next: [8. Moving things](8-move.md)

Two switches in **Settings** decide how far RuneCloud may go. Both are off to begin with.

| Switch | Lets it |
|---|---|
| **Let RuneCloud propose changes** | Make a branch, open a draft pull request and comment on a task, as you. It can't merge or approve one |
| **Let RuneCloud run changes** | Carry out a change you've read and approved, with your sign-in |

## Add a repo

![Repos: two of them, with their pipelines, pull requests, and where Terraform's state is](../repos.webp)

1. **Change**, **Repos**.
2. Paste the repo's address, from GitHub, GitHub Enterprise or Azure DevOps. **Add**.
3. For GitHub, sign in on **Setup** if it asks. Azure DevOps uses your Azure sign-in.
4. Look at **Terraform's state** at the bottom. If yours isn't there, paste the name of the storage account it's in.

**If you can't reach the state,** run `terraform state pull > state.json` where you can, then **Choose a state file**. Delete the file afterwards, because it can hold secrets.

## Find what was changed by hand

![Drift: two settings changed by hand, one thing gone, and what isn't in Terraform](../drift.webp)

1. **Change**, **Drift**.
2. **Changed by hand**: ask the person named why. Then either put it in the code, or let the next apply undo it.
3. **Gone from Azure**: take it out of the code if it's meant to be gone. Otherwise the next apply makes it again, empty.
4. **Not in Terraform**: [take it over](#take-something-over-in-terraform), or leave it.

Azure remembers who did what for 14 days. To compare every setting, run the command at the bottom of the page, and open the file under **Plans**.

## Take something over in Terraform

![Taking over a resource group: 25 things written, and a plan that changes nothing](../take-over.webp)

**You need:** Terraform on this PC, and a bit more than Reader for some things, like storage accounts.

1. On **Drift**, **Write the code** beside the resource group.
2. Untick what shouldn't come along. Leave **Don't let Terraform delete them** on.
3. Pick the repo and folder whose state it should be in. Without one you can copy the code.
4. **Write the code.** It takes a few minutes.
5. Green means a plan changes nothing. Read anything orange, and **Left out**.
6. **Make a plan** to see it with your state.
7. **See what would be opened**, then **Open the draft pull request**.
8. The pipeline's plan should import, and change and destroy nothing. If it says anything else, don't merge.

Try it on something small first. **If some state files couldn't be read**, check that these things aren't in one already.

## Check a Terraform plan

![A plan opened: five things to fix first, four worth a look, and two that couldn't be checked](../plan-open.webp)

1. In the project, run `terraform plan -out=plan.tfplan`.
2. Drop the file on RuneCloud's window, or **Change**, **Plans**, **Open a plan**.
3. **Fix these first** has what would be destroyed with its data, or opened to the internet, and what breaks your rules.
4. Read **Couldn't be checked** yourself.
5. **Copy the change record** gives the text for a ticket, with what it does to the monthly bill.

To do this on every pull request, see [In a pipeline](../../README.md#in-a-pipeline).

## Turn a task into a draft

**You need:** a [model](9-reports.md#choose-a-model), and the repo or project on the Repos page.

![What goes to the model, in full, before it's sent](../task-send.webp)

1. **Change**, **Tasks**. Pick one that's assigned to you.
2. Pick the repo it belongs in. **Work it out**.
3. Read what would go to the model. **Send it**, or **Don't send**.

![The draft: what it understood, the change, and what to check](../task-draft.webp)

4. Read **What it understood** first. If that's wrong, say so at the bottom and **Draft again**.
5. Read every line of the change, and **What stood out to RuneCloud**.
6. **Make a plan.**
7. **See what would be opened.** You see the title, the branch and every word.

![What would be opened, before it is](../task-offer.webp)

8. **Open the draft pull request.** Your pipeline and a reviewer take it from there.

If Terraform isn't the answer, you get a script: see [Run a script](#run-a-script). **Log**, at the top, has everything proposed so far and how it ended.

## Start a new workload

![New workload: what it's called, what it's for, where it runs and its addresses](../start-new.webp)

1. **Change**, **New workload**.
2. Fill in the name, what it's for, the region and the subscription. RuneCloud finds addresses that fit your plan. **Another one** gives the next.
3. **How it's written**: **From scratch**, or **Like one you have** to copy a request or folder in your repo.
4. Pick the repo. **Write it**.

![A new workload copied from an old one, with every swap listed and what to check](../start.webp)

5. Check every swap, and everything orange. Mail addresses, budgets and owners are still the old one's.
6. **See what would be opened**, then **Open the draft pull request**. The addresses are held once it's open.

## Run a change

**You need:** **Let RuneCloud run changes** on, Terraform on this PC, and the rights the change itself needs. What's run is what's on the repo's main branch, so merge first.

![Planning a change: the repo, the folder and the subscription](../change-new.webp)

1. **Change**, **Changes**, **New**.
2. Pick the repo and folder. **Make a plan**. Nothing changes yet.

![The plan: one thing destroyed, one changed and two created, with every setting](../change-plan.webp)

3. Read it, from the top. What's destroyed comes first.
4. Read **What to look at** and **If it has to be undone**. If something is destroyed, check its backup now.

![Approving it, by typing the name of what's destroyed](../change-approve.webp)

5. Approve it. If something is destroyed, access changes, or it's production, you type a name. An approval lasts a day and is for this plan only.
6. **Run it now.** It plans again first. If anything is different, it stops and changes nothing.

![The change running, one step at a time](../change-running.webp)

7. Keep RuneCloud open. **Stop** lets Terraform finish what it's on.

![Done: what was made, changed and destroyed, and what the check afterwards found](../change-done.webp)

8. Read what the check afterwards says. Azure should match the code.

**If it won't run,** it says why. The usual ones: a pipeline already applies this repo, the code has nowhere to keep its state, or your rules say stop. For the last one you write down why it should go ahead.

## Run a script

For one-off things Terraform has no word for, like a restart.

![A script from a task: what it would do first, the real thing, and how to put it back](../script-draft.webp)

1. In **Tasks**, get a draft that's a script. Pick the subscription. **Read it over and run it here**.
2. **Do the dry run** shows what it would do.
3. Read **What it names**. RuneCloud reads those before and after.
4. Approve it, then **Run it now**.

![The script done, step by step, with what it said and what's different](../script.webp)

It needs Azure PowerShell, signed in as the same person as the Azure CLI. Bash scripts can't be run here: paste those in Cloud Shell.

## Change something in production

![A change request for production, with what RuneCloud filled in from the plan](../change-request.webp)

A change is production if its subscription's name says so, or if RuneCloud can't see the subscription. **Treat it as production** makes any change one.

1. Fill in **Why it's needed**, **Who it affects**, the window, and how it'll be tested. RuneCloud fills in the rest from the plan.
2. **Save as Word**, or **Save for ServiceNow** for an import set.
3. Take it to the change board.
4. When it's approved, put in the **Change number** and say that it was.
5. Approve it. It only runs inside the window, and only if it's still what the board saw.
6. Afterwards, **Copy the closing note** for the ticket. The **Change record** report has all of it.
