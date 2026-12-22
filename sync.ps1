# Keeps this folder, GitHub and the mod installed in the game the same.
#
#   .\sync.ps1                        show what differs, change nothing
#   .\sync.ps1 -Pull                  get the newest version from GitHub
#   .\sync.ps1 -Build                 build, test and make dist\AppleMusicVI.zip + dist\AppleMusicVI-VISE.zip
#   .\sync.ps1 -Install               the same, then put it into the runner's mods folder (game closed)
#   .\sync.ps1 -Install -Vise         the same, then put it into a VISE runner's plugins folder (game closed)
#   .\sync.ps1 -Push "What changed"   commit everything and send it to GitHub
#
# -Install and -Push can be given together. -Mods names another mods or plugins folder than the one found beside this folder.
param([switch]$Pull, [switch]$Build, [switch]$Install, [switch]$Vise, [string]$Push, [string]$Mods)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
Set-Location $root

# Native tools write progress to stderr, which Windows PowerShell would treat as an error.
function Invoke-Tool([string]$what, [scriptblock]$run) {
    $ErrorActionPreference = 'Continue'
    $out = & $run 2>&1 | ForEach-Object { "$_" }
    if ($LASTEXITCODE -ne 0) { $out | Select-Object -Last 30 | Write-Host; throw "$what failed (exit code $LASTEXITCODE)" }
    $out
}
function Get-Hash([string]$file) { if (Test-Path -LiteralPath $file) { (Get-FileHash -LiteralPath $file).Hash } else { 'missing' } }

$parts = @(
    @{ From = 'ViceHook\target\release\apple_music_vi.dll'; To = 'AppleMusicVI.asi' },
    @{ From = 'vi_radio\asi\target\release\vi_radio.dll'; To = 'AppleMusicVI\AppleRadio.dll' },
    @{ From = 'ViceHook\LibraryReader.exe'; To = 'AppleMusicVI\LibraryReader.exe' },
    @{ From = 'ViceHook\assets\PhoneDisplay.dll'; To = 'AppleMusicVI\PhoneDisplay.dll' },
    @{ From = 'ViceHook\assets\icon.png'; To = 'scripts\spotify_phone\icon.png' }
)
if (-not $Mods) {
    if ($Vise) {
        $Mods = Get-ChildItem (Split-Path $root) -Directory |
            Where-Object { Test-Path (Join-Path $_.FullName 'vise_core.dll') } |
            ForEach-Object { Join-Path $_.FullName 'plugins' } | Select-Object -First 1
    } else {
        $Mods = Get-ChildItem (Split-Path $root) -Directory -Filter 'LarpMoreBetter*' |
            ForEach-Object { Join-Path $_.FullName 'mods' } |
            Where-Object { Test-Path (Join-Path $_ 'AppleMusicVI.asi') } | Select-Object -First 1
    }
} elseif ($Vise -and (Test-Path (Join-Path $Mods 'vise_core.dll'))) {
    $Mods = Join-Path $Mods 'plugins'
}

function Get-Ahead {
    Invoke-Tool 'git fetch' { git fetch --quiet origin } | Out-Null
    $n = (Invoke-Tool 'git' { git rev-list --left-right --count 'HEAD...origin/main' }) -split '\s+'
    @{ Ours = [int]$n[0]; Theirs = [int]$n[1] }
}
function Assert-NoMerge {
    if (Test-Path .git\MERGE_HEAD) { throw 'A merge was left half-finished. Finish it first: git status says how.' }
}

if ($Pull) {
    Assert-NoMerge
    if (Invoke-Tool 'git' { git status --porcelain }) { throw 'There are changes here that are not on GitHub yet. Push them first: .\sync.ps1 -Push "What changed"' }
    Invoke-Tool 'git pull' { git pull --no-edit origin main } | Select-Object -Last 3 | Write-Host
}

if ($Build -or $Install) {
    Write-Host 'Building...'
    Push-Location ViceHook
    Invoke-Tool 'LibraryReader' { .\build-reader.ps1 } | Out-Null
    $env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=home" # this PC's user name stays out of the files
    $cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
    $env:CFLAGS = $env:CXXFLAGS = "/d1trimfile:$((New-Object -ComObject Scripting.FileSystemObject).GetFolder($cargo).ShortPath)\ /d1trimfile:$cargo\"
    Invoke-Tool 'AppleMusicVI.asi' { cargo build --release } | Out-Null
    # the tests load ViceHook.dll: the stand-in for it
    Push-Location mock
    Invoke-Tool 'the stand-in for the game' { rustc --edition 2021 -O --crate-type cdylib -A warnings host.rs -o ViceHook.dll } | Out-Null
    Pop-Location
    $path = $env:PATH
    $env:PATH = "$root\ViceHook\mock;$path"
    Invoke-Tool 'AppleMusicVI tests' { cargo test --release } | Select-String 'test result: \w+\. [1-9]' | Write-Host
    $env:PATH = $path
    Pop-Location
    Push-Location vi_radio\asi
    Invoke-Tool 'AppleRadio.dll' { cargo build --release } | Out-Null
    Invoke-Tool 'AppleRadio tests' { cargo test --release } | Select-String 'test result' | Write-Host
    Pop-Location
    Invoke-Tool 'package' { python ViceHook\package.py } | Write-Host
}

if ($Install) {
    if (-not $Mods) { throw 'No runner with the mod found beside this folder. Give its mods folder: -Mods "C:\...\mods"' }
    if (Get-Process larp -ErrorAction SilentlyContinue) { throw 'The game is running. Close it and run this again.' }
    $backup = Join-Path $root ('archive\installed-' + (Get-Date -Format 'yyyy-MM-dd_HHmmss'))
    foreach ($p in $parts) {
        $old = Join-Path $Mods $p.To
        if (Test-Path -LiteralPath $old) {
            $keep = Join-Path $backup $p.To
            New-Item -ItemType Directory -Force (Split-Path $keep) | Out-Null
            Copy-Item -LiteralPath $old $keep
        }
        New-Item -ItemType Directory -Force (Split-Path $old) | Out-Null
        Copy-Item -LiteralPath $p.From $old -Force
    }
    # the player's own settings (volume and so on) stay
    $toml = Join-Path $Mods 'AppleMusicVI\vi_radio.toml'
    if (-not (Test-Path -LiteralPath $toml)) { Copy-Item ViceHook\assets\vi_radio.toml $toml }
    Write-Host "Installed into $Mods"
    Write-Host "The version before it: $backup"
}

if ($Push) {
    Assert-NoMerge
    Invoke-Tool 'git add' { git add -A } | Out-Null
    if (Invoke-Tool 'git' { git status --porcelain }) { Invoke-Tool 'git commit' { git commit -m $Push } | Select-Object -First 1 | Write-Host }
    if ((Get-Ahead).Theirs -gt 0) { Invoke-Tool 'git pull (GitHub has newer changes; a conflict has to be settled by hand)' { git pull --no-edit origin main } | Out-Null }
    Invoke-Tool 'git push' { git push origin HEAD:main } | Select-Object -Last 1 | Write-Host
}

# ---- what is where
$n = Get-Ahead
$dirty = @(Invoke-Tool 'git' { git status --porcelain }).Count
Write-Host ''
Write-Host ("Folder and GitHub: " + $(if ($dirty -eq 0 -and $n.Ours -eq 0 -and $n.Theirs -eq 0) { 'the same' }
    else { "$dirty changed files not committed, $($n.Ours) commits not on GitHub, $($n.Theirs) newer commits on GitHub" }))
if (-not $Mods) { Write-Host 'Installed mod: none found beside this folder'; return }
$other = @($parts | Where-Object { (Get-Hash $_.From) -ne (Get-Hash (Join-Path $Mods $_.To)) })
Write-Host ("Last build and installed mod: " + $(if ($other.Count -eq 0) { 'the same' } else { 'different: ' + (($other | ForEach-Object { $_.To }) -join ', ') }))
foreach ($c in @(@('ViceHook\src', $parts[0].From), @('vi_radio\asi\src', $parts[1].From), @('ViceHook\LibraryReader.cs', $parts[2].From))) {
    $new = Get-ChildItem $c[0] -Recurse -File | Sort-Object LastWriteTime | Select-Object -Last 1
    $made = Get-Item $c[1] -ErrorAction SilentlyContinue
    if (-not $made -or $new.LastWriteTime -gt $made.LastWriteTime) { Write-Host "$($new.Name) is newer than the last build. Run .\sync.ps1 -Build" }
}
