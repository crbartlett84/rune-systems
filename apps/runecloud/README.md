# RuneCloud

What's in Azure, what's there that you can't see, what it costs, and what a Terraform plan would really do. For Windows. Run
`RuneCloud.exe`; there's nothing to install for the app itself. **It only reads.** It has no way to change Azure or to
apply a plan.

## Setup

The first time, RuneCloud opens on **Setup**, which checks three things and can do each for you:

1. **Azure CLI**, which holds your sign-in. Installing it needs an administrator.
2. **Terraform or OpenTofu**, only for opening saved plan files. If you don't open those, say you don't need it.
3. **Signed in to Azure.** It asks Microsoft whether the sign-in still works, not only whether there is one.

Installs go through Windows' own installer, winget, in a window where you can see and answer it. If winget is missing or
your company blocks it, Setup links to each maker's page and looks again when you come back. Who you're signed in as is
always at the top of the window. Only the public Azure cloud works so far, not the government or China ones.

## Inventory and blind spots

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

## Costs

After the inventory, RuneCloud asks what each subscription has cost this month and last. It shows the month so far, where
it's heading, each day, and the total by subscription, service, resource group, resource or tag. It lists what went up,
your budgets, and what looks paid for and not used: disks nothing is attached to, addresses nothing uses, VMs that were shut
down without being released, empty app service plans, NAT gateways and load balancers with nothing behind them, cut-off
private endpoints, and snapshots older than 90 days. **Copy as a table** pastes into Excel.

- You need the Cost Management Reader role, or Reader. With an Enterprise or Customer Agreement, a billing administrator
  also has to let Azure users see charges. A subscription whose costs can't be read is a blind spot, and the total says so.
- Azure's costs run a day or two behind, so comparisons stop two days ago. Azure also limits how fast it answers, so many
  subscriptions take a few minutes.
- These are charges before tax and credits, as Azure shows them. Different currencies are never added together.

## Repos

Paste the address of a repo on GitHub, GitHub Enterprise or Azure DevOps. RuneCloud shows its latest pipeline runs on the
main branch, which ones are waiting for someone's approval, and the open pull requests with how their checks went.

It never writes to a repo, and it keeps no tokens. GitHub sign-ins belong to the GitHub CLI, which Setup can install, and
Azure DevOps uses your Azure sign-in, so the account has to be from the organization's own tenant.

## Drift

Drift compares what Terraform looks after with what's in Azure:

| | |
|---|---|
| **Changed by hand** | A person changed something Terraform looks after, and it hasn't been put back. You see who, when, how, each setting before and after, and a link to the line of code |
| **Gone from Azure** | Terraform still has it, but it's been deleted |
| **Not in Terraform** | It's in Azure and in no state file. **Copy import blocks** gives you the code to bring it in without making it again |

For this it needs Terraform's state. It finds the storage account in your code or pipeline files when it's written there.
If it isn't, add the account's name on Repos. You need the Storage Blob Data Reader role on it, and to be on a network it
answers to. If you can't reach it, choose a copy made with `terraform state pull > state.json`. State can hold secrets, so
RuneCloud keeps only each thing's address and ID, and you should delete the copy when you're done. State in HCP Terraform or
in another cloud can't be read directly, but a copy can.

What it can't see is listed as a blind spot. "Changed by hand" goes by Azure's change history, which lasts 14 days, plus what
RuneCloud has read before. To compare every setting instead, run `terraform plan -refresh-only -out=drift.tfplan` and open
the file in Plan.

## Plan

Open a saved plan, or drop one on the window. `terraform plan -out=plan.tfplan` makes one, and so does `tofu`. The output of `terraform show -json plan.tfplan` works without Terraform.

You get what's destroyed or replaced first, with the setting that forces it, then everything else. Changes that only touch
tags are folded away. **Copy the change record** gives you text for a ticket. It also says what the plan does to the monthly bill, from Azure's public price list. That covers virtual machines, disks,
public addresses, app service plans, firewalls, Bastion, NAT, VPN and application gateways, load balancers and private
endpoints. Anything charged by use, or that it has no price for, is named rather than left out. Only sizes and regions are
sent, without your sign-in.

Values Terraform marks as secret, and
settings with names like password or key, are hidden everywhere.

## Your rules

Without any, RuneCloud flags ports other than 80 and 443 opened to the internet, public endpoints, and data that would be
lost. To add your own, choose **Start a new one** in Settings, or put a `rules.json` beside the program. Everything in it is
optional:

```json
{
  "name": "Contoso rules",
  "inbound_ports": [443],
  "regions": ["canadacentral", "canadaeast"],
  "address_space": ["10.20.0.0/16"],
  "names": { "azurerm_resource_group": ["rg-*-dev", "rg-*-prod"] },
  "precious": ["azurerm_storage_account", "azurerm_mssql_database"]
}
```

With `inbound_ports`, only those ports may be opened, whoever they're opened to. `precious` lists the kinds that lose something for good when they're destroyed. Leave it out to use the built-in list.

## In a pipeline

`runecloud-check` does the same check without a window, on Windows and Linux. It never contacts your Azure.

```yaml
- run: terraform plan -out=plan.tfplan && terraform show -json plan.tfplan > plan.json
- run: ./runecloud-check plan.json --rules rules.json >> "$GITHUB_STEP_SUMMARY"
```

Add `--prices USD`, or your own currency, for the cost. It ends with 1 if something breaks a rule and 2 if the plan couldn't be read. `--strict` also ends with 1 for anything
that couldn't be checked. `plan.json` can hold secrets, so don't keep it as an artifact.

## What it leaves on the PC

The last inventory, costs and repos read, your settings and the blind spots you know about, in `%APPDATA%\Rune Systems\RuneCloud`, locked to your
Windows account. Sign-ins stay with the Azure CLI and the GitHub CLI. It asks key vaults for names and dates, never values.

Free and open source under the GPL v3.
