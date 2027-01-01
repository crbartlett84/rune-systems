# Takes the pictures in shots.txt. Needs a RuneCloud built with --features drive, and for the last few, Terraform or OpenTofu.
# The folder modules has stand-ins for Azure PowerShell that only pretend, so no script here reaches anything.
#   .\take.ps1 -Exe rc-test.exe -Out pictures            all of them
#   .\take.ps1 -Exe rc-test.exe -Out pictures -Only home,costs
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Out, [string[]]$Only = @(), [string]$Shots = "$PSScriptRoot\shots.txt")
$Exe = (Resolve-Path $Exe).Path; New-Item -ItemType Directory $Out -Force | Out-Null; $Out = (Resolve-Path $Out).Path; $own = Join-Path $env:TEMP "runecloud-pictures-$PID"; $bad = 0; $groups = @(); $g = $null
foreach ($l in Get-Content $Shots -Encoding UTF8) { if (!$l.Trim() -or $l[0] -eq ';') { continue }; if ($l[0] -eq '=') { $p = $l.Substring(1).Trim() -split '\s+'; $g = @{ name = $p[0]; scene = $p[1]; size = $p[2]; demo = $p[3] -eq 'demo'; lines = @() }; $groups += $g } else { $g.lines += $l } }
foreach ($g in $groups) {
  if ($Only.Count -and $g.name -notin $Only) { continue }; "== $($g.name)"; Remove-Item $own -Recurse -Force -ErrorAction SilentlyContinue
  $i = New-Object Diagnostics.ProcessStartInfo $Exe; $i.UseShellExecute = $false; $i.RedirectStandardInput = $i.RedirectStandardOutput = $i.RedirectStandardError = $true; if ($g.demo) { $i.Arguments = '--demo' }
  foreach ($e in @{ GPUI_KIT_DRIVER = 'stdin'; GPUI_KIT_DRIVER_SIZE = $g.size; RUNECLOUD_SETTINGS = "$own\settings"; RUNECLOUD_PRETEND = $g.scene; PSModulePath = "$PSScriptRoot\modules;$env:PSModulePath"; AZURE_CONFIG_DIR = "$own\az" }.GetEnumerator()) { $i.EnvironmentVariables[$e.Key] = $e.Value }
  $p = [Diagnostics.Process]::Start($i); $null = $p.StandardError.ReadToEndAsync(); Start-Sleep -Milliseconds 1500
  # The demo reads by itself. The other one has to be asked.
  $lines = @(if ($g.demo) { 'wait 16000' } else { 'wait 1500'; 'key f5'; 'wait 15000'; 'click id:news-later'; 'wait 300' }) + $g.lines
  foreach ($l in $lines) {
    if ($p.HasExited) { "   it closed by itself"; $bad++; break }; if ($l -like 'shot *') { $l = "screenshot $Out\$($l.Substring(5).Trim()).png" }
    $p.StandardInput.WriteLine($l); $p.StandardInput.Flush(); $t = $p.StandardOutput.ReadLineAsync(); if (!$t.Wait(60000)) { "   no answer to: $l"; $bad++; break }; if ($t.Result -notmatch '"ok":true') { "   $l => $($t.Result.Substring(0, [math]::Min(170, $t.Result.Length)))"; $bad++ }
  }
  if (!$p.HasExited) { $p.Kill(); $null = $p.WaitForExit(3000) }
}
Remove-Item $own -Recurse -Force -ErrorAction SilentlyContinue; "$bad went wrong"; exit [int]($bad -gt 0)
