# RuneCloud: reads what's in Hyper-V or in Virtual Machine Manager. It only looks. Nothing here changes anything.
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'; $WarningPreference = 'SilentlyContinue'
try { [Console]::OutputEncoding = New-Object Text.UTF8Encoding $false } catch { }
$in = [Console]::In.ReadLine() | ConvertFrom-Json
function Got([string]$json) { if ($json) { [Console]::Out.WriteLine('{"got":' + $json + '}') } else { throw 'It gave no answer.' } }
function Say($k, $v) { [Console]::Out.WriteLine((@{ $k = $v } | ConvertTo-Json -Depth 8 -Compress)) }
$way = @{}; if ($in.user) { $way.Credential = New-Object Management.Automation.PSCredential $in.user, (ConvertTo-SecureString $in.secret -AsPlainText -Force) }
$here = @('localhost', '.', $env:COMPUTERNAME)
function Ask([string]$at, [scriptblock]$what) { if ($here -contains $at.Split('.')[0] -and -not $in.user) { & $what } else { Invoke-Command -ComputerName $at -ScriptBlock $what @way } }

$nodes = {
  $d = ''; try { $c = Get-CimInstance Win32_ComputerSystem; if ($c.PartOfDomain) { $d = $c.Domain } } catch { }
  $l = @(); if (Get-Command Get-ClusterNode -ErrorAction SilentlyContinue) { try { $l = @(Get-ClusterNode | ForEach-Object { @{ name = $_.Name; up = ("$($_.State)" -eq 'Up') } }) } catch { } }
  @{ me = $env:COMPUTERNAME; domain = $d; nodes = $l } | ConvertTo-Json -Depth 4 -Compress
}

$one = {
  $ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
  if (-not (Get-Command Get-VM -ErrorAction SilentlyContinue)) { throw 'NOHYPERV' }
  $gaps = New-Object Collections.ArrayList; $os = @{}
  try { foreach ($k in Get-CimInstance -Namespace root\virtualization\v2 -ClassName Msvm_KvpExchangeComponent) { foreach ($x in $k.GuestIntrinsicExchangeItems) { $p = ([xml]$x).INSTANCE.PROPERTY; $n = ($p | Where-Object { $_.NAME -eq 'Name' }).VALUE; if ($n -eq 'OSName') { $os["$($k.SystemName)".ToUpper()] = ($p | Where-Object { $_.NAME -eq 'Data' }).VALUE } } } } catch { [void]$gaps.Add("Which system each machine runs: $($_.Exception.Message)") }
  $out = foreach ($v in @(Get-VM)) {
    $disks = @(foreach ($h in @($v.HardDrives)) {
      $d = @{ name = "$($h.ControllerType) $($h.ControllerNumber):$($h.ControllerLocation)"; gb = 0; used = 0; raw = $false; shared = [bool]$h.SupportPersistentReservations; read = $true }
      if ($null -ne $h.DiskNumber -or -not $h.Path) { $d.raw = $true; try { $d.gb = [double](Get-Disk -Number $h.DiskNumber).Size / 1GB } catch { $d.read = $false } }
      else { if ($h.Path -match '\.vhds$') { $d.shared = $true }; try { $i = Get-VHD -Path $h.Path; $d.gb = [double]$i.Size / 1GB; $d.used = [double]$i.FileSize / 1GB; $n = 0; while ($i.ParentPath -and $n -lt 40) { $i = Get-VHD -Path $i.ParentPath; $d.used += [double]$i.FileSize / 1GB; $n++ } } catch { $d.read = $false; [void]$gaps.Add("$($v.Name): $($h.Path): $($_.Exception.Message)") } }
      $d })
    $safe = $false; if ($v.Generation -eq 2) { try { $safe = "$((Get-VMFirmware -VM $v).SecureBoot)" -eq 'On' } catch { } }
    $snaps = 0; try { $snaps = @(Get-VMSnapshot -VM $v).Count } catch { }
    @{ id = "$($v.Id)"; name = $v.Name; on = ("$($v.State)" -eq 'Running'); cores = [int]$v.ProcessorCount; mem = [double][Math]::Max($v.MemoryStartup, $v.MemoryAssigned) / 1GB; dynamic = [bool]$v.DynamicMemoryEnabled; top = [double]$v.MemoryMaximum / 1GB; gen = [int]$v.Generation; secure = $safe; os = "$($os["$($v.Id)".ToUpper()])"; host = $env:COMPUTERNAME; disks = $disks; snaps = $snaps; nets = @($v.NetworkAdapters | ForEach-Object { if ($_.SwitchName) { $t = 0; try { $t = [int]$_.VlanSetting.AccessVlanId } catch { }; if ($t) { "$($_.SwitchName), VLAN $t" } else { $_.SwitchName } } }); copied = ("$($v.ReplicationState)" -notin @('', 'Disabled')); note = "$($v.Notes)" }
  }
  @{ vms = @($out); gaps = @($gaps) } | ConvertTo-Json -Depth 8 -Compress
}

$vmm = {
  $ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
  if (-not (Get-Module -ListAvailable VirtualMachineManager)) { throw 'NOVMM' }
  Import-Module VirtualMachineManager -DisableNameChecking; $s = Get-SCVMMServer -ComputerName localhost
  $out = foreach ($v in @(Get-SCVirtualMachine -VMMServer $s -All)) {
    $disks = @(foreach ($h in @($v.VirtualDiskDrives)) { $k = $h.VirtualHardDisk; @{ name = "$($h.BusType) $($h.Bus):$($h.Lun)"; gb = [double]$k.MaximumSize / 1GB; used = [double]$k.Size / 1GB; raw = [bool]$h.PassThroughDisk -or -not $k; shared = ("$($k.Location)" -match '\.vhds$'); read = [bool]$k } })
    @{ id = "$($v.ID)"; name = $v.Name; on = ("$($v.StatusString)" -eq 'Running' -or "$($v.Status)" -eq 'Running'); cores = [int]$v.CPUCount; mem = [double]$v.Memory / 1024; dynamic = [bool]$v.DynamicMemoryEnabled; top = [double]$v.DynamicMemoryMaximumMB / 1024; gen = [int]$v.Generation; secure = [bool]$v.SecureBootEnabled; os = "$($v.OperatingSystem.Name)"; host = "$($v.VMHost.Name)"; group = "$($v.HostGroupPath)"; kind = "$($v.VirtualizationPlatform)"; disks = $disks; snaps = @($v.VMCheckpoints).Count; nets = @($v.VirtualNetworkAdapters | ForEach-Object { if ($_.VMNetwork) { "$($_.VMNetwork.Name)" } elseif ($_.VirtualNetwork) { "$($_.VirtualNetwork)" } }); copied = [bool]$v.IsPrimaryVM; note = "$($v.Description)" }
  }
  @{ vms = @($out); gaps = @(); templates = @(Get-SCVMTemplate -VMMServer $s).Count } | ConvertTo-Json -Depth 8 -Compress
}

if ($in.vmm) { foreach ($a in $in.at) { Say 'step' "Reading $a"; try { Got (Ask $a $vmm | Select-Object -Last 1) } catch { Say 'bad' @{ at = $a; why = $_.Exception.Message; id = "$($_.FullyQualifiedErrorId)" } } }; return }
$seen = @{}; $todo = New-Object Collections.ArrayList
foreach ($a in $in.at) { Say 'step' "Looking at $a"
  try { $r = Ask $a $nodes | Select-Object -Last 1 | ConvertFrom-Json } catch { Say 'bad' @{ at = $a; why = $_.Exception.Message; id = "$($_.FullyQualifiedErrorId)" }; continue }
  if (@($r.nodes).Count) { foreach ($n in $r.nodes) { $full = if ($r.domain -and $a -match '\.') { "$($n.name).$($r.domain)" } else { $n.name }; if ($n.name -eq $r.me -and $here -contains $a) { $full = $a }; if (-not $seen["$($n.name)"]) { $seen["$($n.name)"] = 1; if ($n.up) { [void]$todo.Add($full) } else { Say 'bad' @{ at = $n.name; why = 'This node of the cluster is down.'; id = 'Down' } } } } }
  elseif (-not $seen["$($r.me)"]) { $seen["$($r.me)"] = 1; [void]$todo.Add($a) } }
$n = 0; foreach ($a in $todo) { $n++; Say 'step' "Reading $a, $n of $($todo.Count)"; try { Got (Ask $a $one | Select-Object -Last 1) } catch { Say 'bad' @{ at = $a; why = $_.Exception.Message; id = "$($_.FullyQualifiedErrorId)" } } }
