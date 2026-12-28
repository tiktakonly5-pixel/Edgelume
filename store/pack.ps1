# Packs Edgelume.exe for the Microsoft Store.
# The three values are in Partner Center under Product identity:
# .\pack.ps1 -Name "123.Edgelume" -Publisher "CN=..." -Maker "Your publisher name"
param(
    [Parameter(Mandatory)][string]$Name,
    [Parameter(Mandatory)][string]$Publisher,
    [Parameter(Mandatory)][string]$Maker,
    [string]$Title = "Edgelume",
    [string]$Exe,
    [string]$Out,
    [switch]$KeepFolder
)
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
if (-not $Exe) { $Exe = "$root\Edgelume.exe" }
if (-not $Out) { $Out = "$root\Edgelume.msix" }
$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1
if (-not $sdk) { throw "The Windows SDK is missing" }
$bin = $sdk.DirectoryName

$dir = Join-Path $env:TEMP "edgelume-pack"
if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
New-Item $dir -ItemType Directory | Out-Null
Copy-Item $Exe "$dir\Edgelume.exe"
Copy-Item "$PSScriptRoot\images" "$dir\images" -Recurse

# the last number has to stay 0, the Store uses it
$version = (Select-String "$PSScriptRoot\..\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value + ".0"
$esc = { param($s) [Security.SecurityElement]::Escape($s) }
$xml = [IO.File]::ReadAllText("$PSScriptRoot\AppxManifest.xml")
$xml = $xml.Replace("{name}", (& $esc $Name)).Replace("{publisher}", (& $esc $Publisher)).Replace("{maker}", (& $esc $Maker)).Replace("{title}", (& $esc $Title)).Replace("{version}", $version)
[IO.File]::WriteAllText("$dir\AppxManifest.xml", $xml)

# the list of icon sizes
$conf = Join-Path $env:TEMP "edgelume-pri.xml"
& "$bin\makepri.exe" createconfig /cf $conf /dq en-us /pv 10.0.0 /o | Out-Null
if ($LASTEXITCODE) { throw "makepri createconfig failed" }
# one file for all sizes
$c = [IO.File]::ReadAllText($conf) -replace '(?s)<packaging>.*?</packaging>', ''
[IO.File]::WriteAllText($conf, $c)
& "$bin\makepri.exe" new /pr $dir /cf $conf /mn "$dir\AppxManifest.xml" /of "$dir\resources.pri" /o | Out-Null
if ($LASTEXITCODE) { throw "makepri new failed" }

$log = & "$bin\makeappx.exe" pack /d $dir /p $Out /o
if ($LASTEXITCODE) { $log; throw "makeappx failed" }
if (-not $KeepFolder) { Remove-Item $dir -Recurse -Force }
Get-Item $Out | Select-Object FullName, Length
