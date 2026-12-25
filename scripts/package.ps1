#Requires -Version 7.0
[CmdletBinding()]
param([switch]$SkipInstall)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
if (-not $IsWindows -or [System.Runtime.InteropServices.RuntimeInformation]::ProcessArchitecture -ne 'X64') {
    throw 'Use a Windows x64 PowerShell session to build this archive.'
}
function Confirm-BuildStep([string]$Name) {
    if ($LASTEXITCODE -ne 0) { throw "$Name exited with $LASTEXITCODE" }
}

Push-Location -LiteralPath $repo
try {
    $version = (Get-Content apps/desktop/src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Unexpected version' }
    $dest = Join-Path $repo 'artifacts'
    $stage = Join-Path $repo ('work\package-' + [guid]::NewGuid().ToString('N'))
    $portable = Join-Path $stage 'MCDev'
    New-Item -ItemType Directory -Path $portable, $dest -Force | Out-Null
    Push-Location -LiteralPath apps/desktop
    try {
        if (-not $SkipInstall) {
            npm.cmd ci --no-audit --no-fund
            Confirm-BuildStep 'npm ci'
        }
        npm.cmd test
        Confirm-BuildStep 'Frontend tests'
        npm.cmd run build
        Confirm-BuildStep 'Frontend build'
    } finally { Pop-Location }
    cargo test --workspace --locked
    Confirm-BuildStep 'Rust tests'
    cargo build --workspace --release --locked
    Confirm-BuildStep 'Rust release build'

    $metadata = cargo metadata --no-deps --locked --format-version 1 | ConvertFrom-Json
    Confirm-BuildStep 'cargo metadata'
    $bin = Join-Path $metadata.target_directory 'release'
    foreach ($name in 'mcdev.exe','mcdev-desktop.exe') {
        Copy-Item -LiteralPath (Join-Path $bin $name) -Destination $portable
    }
    $cli = Join-Path $portable 'mcdev.exe'
    $actual = & $cli --version
    Confirm-BuildStep 'CLI version'
    if ($actual -ne "mcdev $version") { throw "Unexpected CLI version $actual" }
    New-Item -ItemType File -Path (Join-Path $portable 'portable.flag') | Out-Null
    Copy-Item -LiteralPath 'docs/Quickstart.txt','docs/CLI.md','examples','skills' -Destination $portable -Recurse
    $zip = Join-Path $dest "MCDev-$version-windows-x64.zip"
    Compress-Archive -LiteralPath $portable -DestinationPath $zip -Force -CompressionLevel Optimal
    $sum = (Get-FileHash -Algorithm SHA256 -LiteralPath $zip).Hash.ToLowerInvariant()
    "$sum  $([IO.Path]::GetFileName($zip))" | Set-Content -LiteralPath "$zip.sha256" -Encoding ascii
    Write-Output $zip
    Write-Output $sum
} finally { Pop-Location }
