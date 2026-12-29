"""Writes azure.json: a made-up plan with one of everything RuneCloud looks for."""
import json
def r(addr, actions, before=None, after=None, unknown=None, reason=None, paths=None, bs=None, a_s=None, mode="managed"):
    t, n = addr.split(".")[-2:]; c = {"actions": actions, "before": before, "after": after, "after_unknown": unknown or ({} if after is not None else {}), "before_sensitive": bs if bs is not None else ({} if before else False), "after_sensitive": a_s if a_s is not None else ({} if after else False)}
    if paths: c["replace_paths"] = paths
    o = {"address": addr, "mode": mode, "type": t, "name": n, "provider_name": "registry.terraform.io/hashicorp/azurerm", "change": c}
    if reason: o["action_reason"] = reason
    return o
S = "/subscriptions/11111111-aaaa-4000-8000-000000000002/resourceGroups/rg-payroll-dev/providers/"
vm = {"name": "vm-payroll-01", "location": "canadacentral", "size": "Standard_D2s_v5", "zone": "1", "tags": {"owner": "platform"}}
nsg = lambda rules: {"name": "nsg-payroll-dev-001", "location": "canadacentral", "security_rule": rules, "tags": None}
rule = lambda n, port, src, pri: {"name": n, "priority": pri, "direction": "Inbound", "access": "Allow", "protocol": "Tcp", "destination_port_range": port, "destination_port_ranges": [], "source_address_prefix": src, "source_address_prefixes": []}
changes = [
 r("azurerm_mssql_database.payroll", ["delete", "create"], {"name": "sqldb-payroll", "collation": "SQL_Latin1_General_CP1_CI_AS", "sku_name": "S1", "tags": {}}, {"name": "sqldb-payroll", "collation": "Latin1_General_100_CI_AS", "sku_name": "S1", "tags": {}}, {"id": True}, "replace_because_cannot_update", [["collation"]]),
 r("azurerm_storage_account.old_exports", ["delete"], {"name": "saoldexports001", "location": "canadacentral"}, None, None, "delete_because_no_resource_config"),
 r("azurerm_network_interface.spare", ["delete"], {"name": "nic-spare", "location": "canadacentral"}, None, None, "delete_because_no_resource_config"),
 r("azurerm_network_security_group.payroll", ["update"], nsg([rule("allow-https", "443", "10.20.0.0/22", 100)]), nsg([rule("allow-rdp-temp", "3389", "*", 110), rule("allow-https", "443", "10.20.0.0/22", 100)])),
 r("azurerm_network_security_rule.sql", ["create"], None, {"name": "allow-sql", "direction": "Inbound", "access": "Allow", "destination_port_range": "1433", "destination_port_ranges": None, "source_address_prefix": "10.20.0.0/22", "source_address_prefixes": None}, {"id": True}),
 r("azurerm_resource_group.reports", ["create"], None, {"name": "reports-dev", "location": "eastus", "tags": None}, {"id": True}),
 r("azurerm_virtual_network.reports", ["create"], None, {"name": "vnet-reports-dev-001", "location": "canadacentral", "address_space": ["10.21.4.0/23"], "tags": None}, {"id": True, "guid": True}),
 r("azurerm_virtual_network.lab", ["create"], None, {"name": "vnet-lab-dev-001", "location": "canadacentral", "address_space": ["172.16.0.0/24"], "tags": None}, {"id": True}),
 r("azurerm_storage_account.reports", ["create"], None, {"name": "sareportsdev001", "location": "canadacentral", "public_network_access_enabled": True, "allow_nested_items_to_be_public": False}, {"id": True, "primary_access_key": True}, a_s={"primary_access_key": True}),
 r("azurerm_key_vault.reports", ["create"], None, {"name": "kv-reports-dev-001", "location": "canadacentral"}, {"id": True, "public_network_access_enabled": True}),
 r("azurerm_role_assignment.pipeline", ["create"], None, {"role_definition_name": "Contributor", "scope": "/subscriptions/11111111-aaaa-4000-8000-000000000002"}, {"id": True, "principal_id": True}),
 r("azurerm_linux_web_app.reports", ["update"], {"name": "app-reports-dev", "location": "canadacentral", "app_settings": {"DB_PASSWORD": "open-sesame", "MODE": "dev"}, "https_only": False}, {"name": "app-reports-dev", "location": "canadacentral", "app_settings": {"DB_PASSWORD": "abracadabra", "MODE": "test"}, "https_only": True}, None, bs={"app_settings": {"DB_PASSWORD": True}}, a_s={"app_settings": {"DB_PASSWORD": True}}),
 r("azapi_resource.hub_rule", ["create"], None, {"type": "Microsoft.Network/networkSecurityGroups@2024-05-01", "name": "nsg-hub-dev-001", "location": "canadacentral", "body": {}}, {"id": True}),
 r("azurerm_linux_virtual_machine.vm1", ["update"], vm, {**vm, "size": "Standard_D4s_v5"}),
 r("data.azurerm_client_config.me", ["read"], None, {}, mode="data"),
 r("azurerm_route_table.payroll", ["no-op"], {"name": "rt"}, {"name": "rt"}),
] + [r(f"azurerm_managed_disk.d{i}", ["update"], {"name": f"disk-{i}", "tags": {"owner": "nobody"}}, {"name": f"disk-{i}", "tags": {"owner": "platform"}}) for i in range(1, 8)]
json.dump({"format_version": "1.2", "terraform_version": "1.17.3", "planned_values": {}, "resource_changes": changes, "resource_drift": [r("azurerm_storage_account.reports_old", ["update"], {"name": "sa", "min_tls_version": "TLS1_2"}, {"name": "sa", "min_tls_version": "TLS1_0"})], "output_changes": {}, "timestamp": "2026-12-29T13:00:00Z", "applyable": True, "complete": True, "errored": False}, open(__file__.replace("make-azure.py", "azure.json"), "w"), indent=1)
