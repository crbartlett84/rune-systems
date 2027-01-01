# Makes the package for the Microsoft Store from a built RuneCloud.exe. It isn't signed: the Store signs what it publishes.
# The name and publisher come from Partner Center, under Product identity. Without them it makes one to test with.
param([Parameter(Mandatory)][string]$Exe, [string]$Out = 'RuneCloud.msix', [string]$Name = 'RuneSystems.RuneCloud.Test', [string]$Publisher = 'CN=RuneCloud test', [string]$PublisherName = 'Rune Systems (test)', [string]$Title = 'RuneCloud', [switch]$Store)
$ErrorActionPreference = 'Stop'; $here = $PSScriptRoot
$v = (Get-Item $Exe).VersionInfo.ProductVersion; if ($v -notmatch '^\d+\.\d+\.\d+$') { throw "$Exe says its version is '$v'." }
if ($Store -and ($v -match '^0\.' -or $Publisher -eq 'CN=RuneCloud test')) { throw "The Store doesn't take version 0.x, and it needs the publisher from Partner Center. This is $v from $Publisher." }
$bin = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 | ForEach-Object DirectoryName; if (!$bin) { throw 'The Windows SDK is needed for makeappx.' }
$d = Join-Path ([IO.Path]::GetTempPath()) "runecloud-pack-$PID"; New-Item -ItemType Directory $d | Out-Null
try {
  Copy-Item $Exe "$d\RuneCloud.exe"; Copy-Item "$here\Assets" $d -Recurse; Copy-Item "$here\..\..\..\LICENSE" $d
  $x = [IO.File]::ReadAllText("$here\Package.appxmanifest"); foreach ($p in @{ NAME = $Name; PUBLISHER = $Publisher; PUBLISHERNAME = $PublisherName; TITLE = $Title; VERSION = "$v.0" }.GetEnumerator()) { $x = $x.Replace("@$($p.Key)@", [Security.SecurityElement]::Escape($p.Value)) }; [IO.File]::WriteAllText("$d\AppxManifest.xml", $x)
  & "$bin\makepri.exe" createconfig /cf "$d.xml" /dq en-US /o | Out-Null; if ($LASTEXITCODE) { throw 'makepri createconfig failed' }
  & "$bin\makepri.exe" new /pr $d /cf "$d.xml" /of "$d\resources.pri" /mn "$d\AppxManifest.xml" /o | Out-Null; if ($LASTEXITCODE) { throw 'makepri new failed' }
  & "$bin\makeappx.exe" pack /d $d /p $Out /o; if ($LASTEXITCODE) { throw 'makeappx failed' }
  "$Out, version $v.0, from $Publisher"
} finally { Remove-Item $d, "$d.xml" -Recurse -Force -ErrorAction SilentlyContinue }
