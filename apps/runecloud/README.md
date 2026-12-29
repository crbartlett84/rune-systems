# RuneCloud

What's in Azure, what's there that you can't see, and what a Terraform plan would really do. For Windows. There's
nothing to install, but it signs in through the [Azure CLI](https://learn.microsoft.com/cli/azure/install-azure-cli-windows),
so that has to be there. **It only reads.** It has no way to change Azure or to apply a plan.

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

## Plan

Open a saved plan, or drop one on the window. `terraform plan -out=plan.tfplan` makes one, and Terraform has to be on the
PC to open it. The output of `terraform show -json plan.tfplan` works without Terraform.

You get what's destroyed or replaced first, with the setting that forces it, then everything else. Changes that only touch
tags are folded away. **Copy the change record** gives you text for a ticket. Values Terraform marks as secret, and
settings with names like password or key, are hidden everywhere.

## Your rules

Put a `rules.json` beside the program, or choose one in Settings. Everything in it is optional:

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

`precious` lists the kinds that lose something for good when they're destroyed. Leave it out to use the built-in list.

## In a pipeline

`runecloud-check` does the same check without a window, on Windows and Linux. It never contacts Azure.

```yaml
- run: terraform plan -out=plan.tfplan && terraform show -json plan.tfplan > plan.json
- run: ./runecloud-check plan.json --rules rules.json >> "$GITHUB_STEP_SUMMARY"
```

It ends with 1 if something breaks a rule and 2 if the plan couldn't be read. `--strict` also ends with 1 for anything
that couldn't be checked. `plan.json` can hold secrets, so don't keep it as an artifact.

## What it leaves on the PC

The last inventory, your settings and the blind spots you know about, in `%APPDATA%\Rune Systems\RuneCloud`, locked to your
Windows account. The sign-in stays with the Azure CLI. It asks key vaults for names and dates, never values.

Free and open source under the GPL v3.
