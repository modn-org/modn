<#
.SYNOPSIS
Builds and launches a local development Modn instance isolated from an installed stable Modn.

.DESCRIPTION
Runs the local build of modn-desktop.exe with --dev (using Tauri identifier
org.modn.desktop.dev, window title "Modn (Dev)", and default state directory
%LOCALAPPDATA%\modn-dev) so it can run side-by-side with an installed stable
Modn without colliding on single-instance, WebView2 data, or state.sqlite.

The archive cache is also separate, because this script ignores MODN_CACHE. The
Nexus Mods key in the Windows credential store is shared with the installed
Modn: "-Cli auth nexus clear" also signs the installed Modn out.

Pass -Cli to invoke the locally built modn.exe against the same isolated dev
state directory instead of launching the desktop window.

.EXAMPLE
.\scripts\dev.ps1

.EXAMPLE
.\scripts\dev.ps1 -NoBuild

.EXAMPLE
.\scripts\dev.ps1 -Cli game list
#>
[CmdletBinding(PositionalBinding = $false)]
param(
  [string] $StateDir = (Join-Path $env:LOCALAPPDATA 'modn-dev'),
  [switch] $NoBuild,
  [switch] $Release,
  [switch] $SkipBucketUpdate,
  [switch] $DefaultTheme,
  [switch] $Cli,
  [Parameter(ValueFromRemainingArguments = $true)]
  [string[]] $RemainingArgs
)

$ErrorActionPreference = 'Stop'

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$targetRoot = if ($env:CARGO_TARGET_DIR) {
  $PSCmdlet.GetUnresolvedProviderPathFromPSPath($env:CARGO_TARGET_DIR)
} else {
  Join-Path $repoRoot 'target'
}
$profileDir = if ($Release) { 'release' } else { 'debug' }
$binDir = Join-Path $targetRoot $profileDir
$cliExe = Join-Path $binDir 'modn.exe'
$desktopExe = Join-Path $binDir 'modn-desktop.exe'
$resolvedStateDir = $PSCmdlet.GetUnresolvedProviderPathFromPSPath($StateDir)

if (-not $NoBuild) {
  $packages = if ($Cli) { @('-p', 'modn-cli') } else { @('-p', 'modn-cli', '-p', 'modn-desktop') }
  $cargoArgs = @('build', '--locked')
  if ($Release) { $cargoArgs += '--release' }
  $cargoArgs += $packages
  Write-Host "Building ($profileDir) in $targetRoot..."
  Push-Location $repoRoot
  try {
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
  } finally {
    Pop-Location
  }
}

if (-not (Test-Path -LiteralPath $cliExe -PathType Leaf)) {
  throw "Missing dev CLI binary at $cliExe. Run without -NoBuild first."
}

$callerCache = $env:MODN_CACHE
$env:MODN_CACHE = $null
try {
  $mainBucketDir = Join-Path $resolvedStateDir 'buckets\main'
  if (-not $SkipBucketUpdate -and -not (Test-Path -LiteralPath (Join-Path $mainBucketDir 'bucket.json') -PathType Leaf)) {
    Write-Host "Bootstrapping main bucket in $resolvedStateDir..."
    & $cliExe --state-dir $resolvedStateDir bucket update
    if ($LASTEXITCODE -ne 0) {
      throw "Dev bucket bootstrap failed (exit $LASTEXITCODE). Re-run with -SkipBucketUpdate if offline."
    }
  }

  if ($Cli) {
    & $cliExe --state-dir $resolvedStateDir @RemainingArgs
    exit $LASTEXITCODE
  }

  if (-not (Test-Path -LiteralPath $desktopExe -PathType Leaf)) {
    throw "Missing dev desktop binary at $desktopExe. Run without -NoBuild first."
  }

  $desktopArgs = @(
    '--dev',
    '--backend', $cliExe,
    '--state-dir', $resolvedStateDir
  )
  if ($DefaultTheme) {
    $desktopArgs += '--default-theme'
  }
  if ($RemainingArgs) {
    $desktopArgs += $RemainingArgs
  }

  Write-Host "Launching Modn (Dev) with state dir $resolvedStateDir"
  & $desktopExe @desktopArgs | Out-Host
  exit $LASTEXITCODE
} finally {
  $env:MODN_CACHE = $callerCache
}
