#Requires -Version 7
<#
.SYNOPSIS
Builds the package for the Microsoft Store: dist\BanglaKeyboard_<version>_x64.msix

.DESCRIPTION
Needs Rust and the packaging tools of the Windows SDK. If the SDK is not
installed, it downloads just those tools from nuget.org (22 MB, once, to target\).
The Store signs the package, so this one is not signed.

.PARAMETER Exe
Package this program instead of building it.

.PARAMETER ForStore
Fail if identity.psd1 does not have the values from Partner Center yet.
#>
[CmdletBinding()]
param([string] $Exe, [switch] $ForStore)

$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$dist = Join-Path $root 'dist'
$work = Join-Path $root 'target\package'

# Pinned, so that nobody can slip in another one.
$toolsUrl = 'https://api.nuget.org/v3-flatcontainer/microsoft.windows.sdk.buildtools/@V@/microsoft.windows.sdk.buildtools.@V@.nupkg'
$toolsVersion = '10.0.28000.3231'
$toolsHash = '8A4264AE5B6294FBE74718F954FE276A5EE88C0DF2B2483A6E5F53CE2BE963D0'

function Find-Tools {
    $kits = "${env:ProgramFiles(x86)}\Windows Kits\10\bin"
    $installed = Get-ChildItem "$kits\10.*\x64\makeappx.exe" -ErrorAction Ignore |
        Sort-Object { [version] $_.Directory.Parent.Name } | Select-Object -Last 1
    if ($installed) { return $installed.DirectoryName }

    $folder = Join-Path $root "target\sdk-tools-$toolsVersion"
    if (-not (Test-Path "$folder\bin")) {
        New-Item -ItemType Directory -Force $folder | Out-Null
        $archive = Join-Path $folder 'tools.zip'
        Write-Host "Downloading the packaging tools $toolsVersion"
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest ($toolsUrl -replace '@V@', $toolsVersion) -OutFile $archive -UseBasicParsing
        if ((Get-FileHash $archive -Algorithm SHA256).Hash -ne $toolsHash) { throw 'The packaging tools are not the ones expected' }
        Expand-Archive $archive $folder
        Remove-Item $archive
    }
    (Get-Item "$folder\bin\*\x64\makeappx.exe").DirectoryName
}

function Invoke-Tool([string] $Path) {
    $output = & $Path @args 2>&1
    if ($LASTEXITCODE -ne 0) { throw "$(Split-Path $Path -Leaf) failed:`n$($output -join "`n")" }
}

$identity = Import-PowerShellDataFile "$PSScriptRoot\identity.psd1"
$isPlaceholder = $identity.Publisher -eq 'CN=00000000-0000-0000-0000-000000000000'
if ($isPlaceholder -and $ForStore) { throw 'Put the values from Partner Center into packaging\windows\identity.psd1 first' }

$match = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "(\d+\.\d+\.\d+)"')
if (-not $match.Success) { throw 'The version in Cargo.toml must be three numbers: the Store has no pre-releases' }
# The Store keeps the fourth number for itself.
$version = "$($match.Groups[1].Value).0"

if (-not $Exe) {
    $cargo = (Get-Command cargo -ErrorAction Ignore)?.Source ?? "$HOME\.cargo\bin\cargo.exe"
    & $cargo build --release --locked -p bangla-windows --manifest-path "$root\Cargo.toml"
    if ($LASTEXITCODE -ne 0) { throw 'The program did not build' }
    $Exe = Join-Path $root 'target\release\BanglaKeyboard.exe'
}

$tools = Find-Tools
if (Test-Path $work) { Remove-Item $work -Recurse -Force }
$content = Join-Path $work 'content'
New-Item -ItemType Directory -Force "$content\Assets", $dist | Out-Null
Copy-Item $Exe "$content\BanglaKeyboard.exe"
Copy-Item "$PSScriptRoot\Assets\*.png" "$content\Assets"

$values = @{
    DISPLAY_NAME = $identity.DisplayName
    NAME = $identity.Name; PUBLISHER = $identity.Publisher; PUBLISHER_DISPLAY_NAME = $identity.PublisherDisplayName
    VERSION = $version; ARCHITECTURE = 'x64'
}
$manifest = Get-Content "$PSScriptRoot\AppxManifest.xml" -Raw
foreach ($name in $values.Keys) { $manifest = $manifest.Replace("@$name@", [Security.SecurityElement]::Escape($values[$name])) }
Set-Content "$content\AppxManifest.xml" $manifest -Encoding utf8NoBOM

# The index by which Windows picks a picture for the size and theme it needs.
Invoke-Tool "$tools\makepri.exe" createconfig /cf "$work\pri.xml" /dq en-us /pv 10.0.0 /o
# By default it splits the index into packages for a bundle, which this is not.
$config = [xml] (Get-Content "$work\pri.xml" -Raw)
$packaging = $config.SelectSingleNode('/resources/packaging')
if ($packaging) { [void] $packaging.ParentNode.RemoveChild($packaging) }
$config.Save("$work\pri.xml")
Invoke-Tool "$tools\makepri.exe" new /pr $content /cf "$work\pri.xml" /mn "$content\AppxManifest.xml" /of "$content\resources.pri" /o

$package = Join-Path $dist "BanglaKeyboard_${version}_x64.msix"
Invoke-Tool "$tools\makeappx.exe" pack /d $content /p $package /o

Write-Host "Built $package"
if ($isPlaceholder) { Write-Warning 'The Store will refuse this package: identity.psd1 still has a placeholder for the publisher.' }
