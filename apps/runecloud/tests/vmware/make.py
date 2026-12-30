"""Makes contoso.xlsx, a made-up RVTools export with one of every obstacle. Needs openpyxl."""
import random, sys
from openpyxl import Workbook
random.seed(7); wb = Workbook(); wb.remove(wb.active)
info = wb.create_sheet("vInfo"); info.append(["VM", "Powerstate", "Template", "SRM Placeholder", "CPUs", "Memory", "NICs", "Disks", "Total disk capacity MiB", "Firmware", "Provisioned MiB", "In Use MiB", "Annotation", "Datacenter", "Cluster", "Host", "OS according to the configuration file", "OS according to the VMware Tools", "VM UUID", "EFI Secure boot"])
disk = wb.create_sheet("vDisk"); disk.append(["VM", "Powerstate", "Disk", "Capacity MiB", "Raw", "Disk Mode", "Sharing mode", "Shared Bus", "VM UUID"])
snap = wb.create_sheet("vSnapshot"); snap.append(["VM", "Powerstate", "Name", "Size MiB (total)", "VM UUID"]); usb = wb.create_sheet("vUSB"); usb.append(["VM", "Powerstate", "Device Type", "Connected", "VM UUID"]); net = wb.create_sheet("vNetwork"); net.append(["VM", "Powerstate", "Network", "Connected", "VM UUID"]); wb.create_sheet("vHost").append(["Host", "Datacenter"])
W19, W22, W16, W12 = ("Microsoft Windows Server %s (64-bit)" % y for y in ("2019", "2022", "2016", "2012")); U, R8 = "Ubuntu Linux (64-bit)", "Red Hat Enterprise Linux 8 (64-bit)"
n = 0
def vm(name, cpu, gb, disks, os, on=True, use=0.55, efi=False, secure=False, template=False, note="", net_name="VLAN 20 Servers", **odd):
    global n; n += 1; uid = "4210%04x-0000-4000-8000-%012x" % (n, n); p = "poweredOn" if on else "poweredOff"; total = sum(disks) * 1024
    info.append([name, p, template, False, cpu, int(gb * 1024), 1, len(disks), total, "efi" if efi else "bios", total + int(gb * 1024), int(total * use), note, "Toronto", "Cluster-01", "esx-0%d.contoso.example" % (n % 4 + 1), os if "config" not in odd else odd["config"], None if odd.get("no_tools") else os, uid, secure])
    for i, d in enumerate(disks): disk.append([name, p, "Hard disk %d" % (i + 1), d * 1024, i == odd.get("raw", -1), "independent_persistent" if i == odd.get("apart", -1) else "persistent", "sharingNone", "physicalSharing" if i in odd.get("shared", ()) else "noSharing", uid])
    for i in range(odd.get("snaps", 0)): snap.append([name, p, "before update", 2048, uid])
    if odd.get("usb"): usb.append([name, p, "USB", True, uid])
    net.append([name, p, net_name, True, uid])
for i in (1, 2, 3): vm("payroll-web-0%d" % i, 2, 8, [80], W19, use=.4)
vm("payroll-app-01", 4, 16, [80, 200], W19); vm("payroll-db-01", 8, 64, [100, 500, 500], W19, use=.7, snaps=2)
for i in (1, 2): vm("intranet-web-0%d" % i, 2, 4, [60], U, efi=True, use=.3)
vm("intranet-db-01", 4, 32, [60, 300], U, efi=True); vm("files-01", 4, 16, [100, 4000, 6000], W22, efi=True, secure=True, use=.8); vm("print-01", 2, 4, [80], W16)
vm("erp-app-01", 8, 32, [120, 200], W12); vm("erp-app-02", 8, 32, [120, 200], W12); vm("erp-sql-01", 16, 128, [120, 1000, 1000, 500], W16, shared=(1, 2, 3)); vm("erp-sql-02", 16, 128, [120, 1000, 1000, 500], W16, shared=(1, 2, 3))
vm("scada-gw-01", 2, 4, [60], "Microsoft Windows 7 (32-bit)"); vm("licence-01", 1, 2, [40], W16, usb=True); vm("reports-01", 4, 24, [100, 800], W19, apart=1); vm("archive-01", 2, 8, [100, 8000], W19, raw=1)
vm("old-crm-01", 4, 16, [100], "Microsoft Windows Server 2008 R2 (64-bit)", on=False); vm("test build_7", 2, 8, [80], R8, on=False); vm("analytics-01", 64, 1024, [200, 4000], R8, efi=True); vm("vcenter-01", 4, 19, [50] * 4, "VMware Photon OS (64-bit)"); vm("lab-01", 2, 4, [60], "Microsoft Windows Server 2016 or later (64-bit)", no_tools=True)
for i in range(1, 9): vm("shop-web-%02d" % i, 4, 8, [60], U, efi=True, use=.35, net_name="VLAN 30 Web")
vm("shop-db-01", 12, 96, [100, 1500], R8, efi=True, use=.6, net_name="VLAN 30 Web"); vm("dc-01", 2, 8, [100], W22, efi=True); vm("dc-02", 2, 8, [100], W22, efi=True); vm("tpl-win2022", 2, 4, [80], W22, template=True)
wb.save(sys.argv[1] if len(sys.argv) > 1 else "contoso.xlsx")
