# Installs the package, opens it, looks at what it did, and takes it away again. For a machine that's thrown away afterwards, like GitHub's: it trusts a certificate it makes itself.
param([Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$Package)
$ErrorActionPreference = 'Stop'; $bad = @(); function Check($what, $ok) { if ($ok) { "ok    $what" } else { "WRONG $what"; $script:bad += $what } }
$old = "$env:APPDATA\Rune Systems\RuneCloud"; $name = 'RuneSystems.RuneCloud.Test'; if (Get-AppxPackage $name) { throw 'It is installed already.' }; if (Test-Path $old) { throw "There are real settings in $old." }
function Window($p) { foreach ($i in 1..80) { Start-Sleep -Milliseconds 500; $p.Refresh(); if ($p.HasExited -or $p.MainWindowTitle -like '*RuneCloud*') { break } }; !$p.HasExited -and $p.MainWindowTitle -like '*RuneCloud*' }
function Shut($p) { Start-Sleep 6; $p.Refresh(); $null = $p.CloseMainWindow(); $p.WaitForExit(15000) }

"The copy from the zip, so there are settings to bring along"
$p = Start-Process $Exe -PassThru; $null = $p.Handle; Check 'the zip copy opens' (Window $p); Check 'and closes' (Shut $p); Check 'it left settings' (Test-Path "$old\audit.dat")

"Installing"
$c = New-SelfSignedCertificate -Type Custom -Subject 'CN=RuneCloud test' -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}') -NotAfter (Get-Date).AddDays(1)
$tool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" | Select-Object -Last 1; & $tool.FullName sign /fd SHA256 /sha1 $c.Thumbprint $Package; if ($LASTEXITCODE) { throw 'signtool failed' }
Export-Certificate -Cert $c -FilePath "$env:TEMP\rc.cer" | Out-Null; Import-Certificate "$env:TEMP\rc.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
Add-AppxPackage $Package; $a = Get-AppxPackage $name; Check 'it installs' ($null -ne $a); $fam = $a.PackageFamilyName; $own = "$env:LOCALAPPDATA\Packages\$fam\LocalState\RuneCloud"; "      $($a.PackageFullName)"

"Opening it from the Start menu"
Start-Process "shell:AppsFolder\$fam!RuneCloud"; $p = $null; foreach ($i in 1..40) { Start-Sleep -Milliseconds 500; $p = Get-Process RuneCloud -ErrorAction SilentlyContinue | Where-Object Path -like '*\WindowsApps\*'; if ($p) { break } }
Check 'the packaged copy runs' ($null -ne $p); if ($p) { $null = $p.Handle; Check 'it has a window' (Window $p); Check 'it closes' (Shut $p); Check 'without an error' ($p.ExitCode -eq 0) }
Check 'its settings are where File Explorer can find them' (Test-Path "$own\audit.dat"); Check 'its logs too' (Test-Path "$own\Logs\*")
$log = Get-ChildItem "$own\Logs" -File -Recurse -ErrorAction SilentlyContinue | Get-Content -Raw | Out-String; Check 'the settings came along, and the log says so' ($log -match 'Brought the settings along'); Check 'the log goes on from the old one' (([regex]::Matches($log, 'Opened RuneCloud')).Count -ge 2)
Check 'nothing of it in Windows'' hidden copy of AppData' (!(Test-Path "$env:LOCALAPPDATA\Packages\$fam\LocalCache\Roaming\Rune Systems")); Check 'no extra shortcut' (!(Test-Path "$env:LOCALAPPDATA\Packages\$fam\LocalCache\Roaming\Microsoft\Windows\Start Menu\Programs\RuneCloud.lnk"))

"What programs it starts can see and leave behind"
$d = "$env:USERPROFILE\probe"; New-Item -ItemType Directory $d -Force | Out-Null
@'
$n = $args[0]; foreach ($x in @{ roaming = $env:APPDATA; local = $env:LOCALAPPDATA; temp = $env:TEMP; home = $env:USERPROFILE }.GetEnumerator()) { New-Item -ItemType Directory "$($x.Value)\rcprobe-$n" -Force | Out-Null; Set-Content "$($x.Value)\rcprobe-$n\f.txt" $n }
reg add HKCU\Software\rcprobe-$n /v x /d 1 /f | Out-Null
if ($n -eq 'app') { Start-Process powershell -Wait -WindowStyle Hidden "-NoProfile -ExecutionPolicy Bypass -File $PSCommandPath child"; "app sees the child's temp: $(Test-Path "$env:TEMP\rcprobe-child\f.txt"); roaming: $(Test-Path "$env:APPDATA\rcprobe-child\f.txt")" | Set-Content "$env:USERPROFILE\probe\app.txt" }
if ($n -eq 'child') { "child sees the app's temp: $(Test-Path "$env:TEMP\rcprobe-app\f.txt"); roaming: $(Test-Path "$env:APPDATA\rcprobe-app\f.txt"); $(Get-Process -Id $PID | ForEach-Object Path)" | Set-Content "$env:USERPROFILE\probe\child.txt" }
Set-Content "$env:USERPROFILE\probe\done-$n" 1
'@ | Set-Content "$d\p.ps1"
Invoke-CommandInDesktopPackage -PackageFamilyName $fam -AppId RuneCloud -Command powershell.exe -Args "-NoProfile -ExecutionPolicy Bypass -File $d\p.ps1 app"
foreach ($i in 1..60) { if (Test-Path "$d\done-app") { break }; Start-Sleep 1 }; Get-Content "$d\*.txt"
foreach ($n in 'app', 'child') { foreach ($x in @{ roaming = $env:APPDATA; local = $env:LOCALAPPDATA; temp = $env:TEMP; home = $env:USERPROFILE }.GetEnumerator()) { "      $n's $($x.Key): $(if (Test-Path "$($x.Value)\rcprobe-$n\f.txt") { 'everyone sees it' } else { 'only the package sees it' })" }; "      $n's registry: $(if (Test-Path "HKCU:\Software\rcprobe-$n") { 'everyone sees it' } else { 'only the package sees it' })" }
Check 'programs it starts leave things where everyone sees them' ((Test-Path "$env:APPDATA\rcprobe-child\f.txt") -and (Test-Path "$env:LOCALAPPDATA\rcprobe-child\f.txt")); Check 'and they see the working folders it makes for them' ((Get-Content "$d\child.txt" -ErrorAction SilentlyContinue) -match "temp: True")

"Microsoft's own test, the one the Store runs"
$kit = "${env:ProgramFiles(x86)}\Windows Kits\10\App Certification Kit\appcert.exe"; $r = "$PWD\store-test.xml"
if (Test-Path $kit) { & $kit reset | Out-Null; $t = Start-Process $kit "test -appxpackagepath `"$((Resolve-Path $Package).Path)`" -reportoutputpath `"$r`"" -PassThru -NoNewWindow; if (!$t.WaitForExit(900000)) { $t.Kill(); 'It did not finish in 15 minutes.' }; if (Test-Path $r) { $x = [xml](Get-Content $r -Raw); "      overall: $($x.REPORT.OVERALL_RESULT)"; foreach ($q in $x.SelectNodes('//TEST')) { $w = $q.RESULT.InnerText.Trim(); if ($w -ne 'PASS') { "      $w  $($q.NAME)$(if ($q.OPTIONAL -eq 'TRUE') { ' (optional)' }): $(($q.MESSAGES.MESSAGE.TEXT | Select-Object -First 4) -join ' | ')" } } } else { '      no report' } } else { '      not on this machine' }

"Taking it away"
Get-AppxPackage $name | Remove-AppxPackage; Check 'it uninstalls' (!(Get-AppxPackage $name)); foreach ($i in 1..20) { if (!(Test-Path "$env:LOCALAPPDATA\Packages\$fam")) { break }; Start-Sleep 1 }; Check 'and takes its settings with it' (!(Test-Path $own)); Check 'but not the zip copy''s' (Test-Path "$old\audit.dat")
if ($bad) { "`n$($bad.Count) wrong:"; $bad; exit 1 }; "`nAll as it should be."
