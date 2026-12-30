[CmdletBinding()]
param(
  [Parameter(Mandatory)] [string] $DesktopBinary,
  [Parameter(Mandatory)] [string] $DesktopChecksum,
  [Parameter(Mandatory)] [string] $CliBinary,
  [Parameter(Mandatory)] [string] $PortableZip,
  [Parameter(Mandatory)] [string] $PortableChecksum,
  [Parameter(Mandatory)] [string] $Installer,
  [Parameter(Mandatory)] [string] $InstallerChecksum,
  [Parameter(Mandatory)] [string] $ExpectedVersion,
  [string] $MainBucket,
  [switch] $RunInstallerSmoke
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Assert-That([bool] $Condition, [string] $Message) {
  if (-not $Condition) { throw "desktop smoke test failed: $Message" }
  Write-Host "ok: $Message"
}

function Assert-Sha256([string] $FilePath, [string] $ChecksumPath) {
  $raw = Get-Content -LiteralPath $ChecksumPath -Raw
  if ($raw.Trim() -cnotmatch '^([0-9a-f]{64})(?:\s+\S+)?\s*$') {
    throw "desktop smoke test failed: invalid checksum file $ChecksumPath"
  }
  $expected = $Matches[1]
  $actual = (Get-FileHash -LiteralPath $FilePath -Algorithm SHA256).Hash
  Assert-That ($expected -ieq $actual) "SHA-256 matches $([IO.Path]::GetFileName($ChecksumPath))"
  return $actual.ToLowerInvariant()
}

$desktopSource = (Resolve-Path -LiteralPath $DesktopBinary).Path
$desktopChecksumPath = (Resolve-Path -LiteralPath $DesktopChecksum).Path
$cliSource = (Resolve-Path -LiteralPath $CliBinary).Path
$zipSource = (Resolve-Path -LiteralPath $PortableZip).Path
$zipChecksumPath = (Resolve-Path -LiteralPath $PortableChecksum).Path
$installerSource = (Resolve-Path -LiteralPath $Installer).Path
$installerChecksumPath = (Resolve-Path -LiteralPath $InstallerChecksum).Path
$bucketSource = if ($MainBucket) { (Resolve-Path -LiteralPath $MainBucket).Path } else { $null }

$desktopHash = Assert-Sha256 $desktopSource $desktopChecksumPath
[void] (Assert-Sha256 $zipSource $zipChecksumPath)
[void] (Assert-Sha256 $installerSource $installerChecksumPath)
$cliHash = (Get-FileHash -LiteralPath $cliSource -Algorithm SHA256).Hash.ToLowerInvariant()

$binaryText = [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($desktopSource))
$disallowedImports = [regex]::Matches(
  $binaryText,
  '(?i)(vcruntime\d+(_\d+)?|msvcp\d+|webview2loader)\.dll'
) | ForEach-Object Value | Sort-Object -Unique
Assert-That (-not $disallowedImports) `
  "no Visual C++ runtime or WebView2Loader DLL imports ($($disallowedImports -join ', '))"

$verifyMarkers = @('MODN_VERIFY_CLIPBOARD_FILE', 'MODN_VERIFY_OPEN_FILE', 'MODN_VERIFY_OFFSCREEN') |
  Where-Object { $binaryText.Contains($_) }
Assert-That (-not $verifyMarkers) `
  "no verification-feature hooks embedded ($($verifyMarkers -join ', '))"

$expectedNumeric = ($ExpectedVersion -split '[-+]', 2)[0]
$fileVersion = (Get-Item -LiteralPath $desktopSource).VersionInfo.FileVersion
Assert-That (
  $null -ne $fileVersion -and (
    $fileVersion -eq $ExpectedVersion -or
    $fileVersion -eq $expectedNumeric -or
    $fileVersion -eq "$expectedNumeric.0" -or
    $fileVersion.StartsWith("$expectedNumeric.")
  )
) "modn-desktop.exe FileVersion matches $ExpectedVersion / $expectedNumeric (got $fileVersion)"

$previousPath = $env:Path
$previousLocalAppData = $env:LOCALAPPDATA
$previousBucketSource = $env:MODN_MAIN_BUCKET_SOURCE

$env:Path = ($env:Path -split ';' | Where-Object {
    $_ -and -not (Test-Path -LiteralPath (Join-Path $_ 'cargo.exe')) -and
      -not (Test-Path -LiteralPath (Join-Path $_ 'rustc.exe'))
  }) -join ';'
Assert-That (-not (Get-Command cargo, rustc -ErrorAction SilentlyContinue)) 'cargo and rustc are not on PATH'

$work = Join-Path ([IO.Path]::GetTempPath()) "modn-desktop-smoke-$([guid]::NewGuid().ToString('N'))"
New-Item -ItemType Directory -Path $work | Out-Null
try {
  $portableDir = Join-Path $work 'portable'
  Expand-Archive -LiteralPath $zipSource -DestinationPath $portableDir -Force
  foreach ($required in @('modn.exe', 'modn-desktop.exe', 'LICENSE', 'THIRD_PARTY_NOTICES.md')) {
    Assert-That (Test-Path -LiteralPath (Join-Path $portableDir $required)) `
      "portable ZIP contains $required"
  }
  $zipCliHash = (Get-FileHash -LiteralPath (Join-Path $portableDir 'modn.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
  $zipDesktopHash = (Get-FileHash -LiteralPath (Join-Path $portableDir 'modn-desktop.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
  Assert-That ($zipCliHash -eq $cliHash) 'portable ZIP modn.exe matches released modn.exe'
  Assert-That ($zipDesktopHash -eq $desktopHash) 'portable ZIP modn-desktop.exe matches released modn-desktop.exe'

  $sevenZip = Get-Command 7z -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -First 1
  if (-not $sevenZip) {
    $candidate7z = Join-Path $env:ProgramFiles '7-Zip\7z.exe'
    if (Test-Path -LiteralPath $candidate7z) { $sevenZip = $candidate7z }
  }
  if ($sevenZip) {
    $listing = (& $sevenZip l $installerSource) -join "`n"
    Assert-That ($LASTEXITCODE -eq 0) '7z lists the NSIS installer payload'
    foreach ($required in @('modn-desktop.exe', 'modn.exe', 'LICENSE', 'THIRD_PARTY_NOTICES.md')) {
      Assert-That ($listing.Contains($required)) "NSIS installer payload contains $required"
    }
  } else {
    Write-Host 'skip: 7z not found; skipping NSIS archive listing check'
  }

  if ($RunInstallerSmoke) {
    $env:LOCALAPPDATA = Join-Path $work 'portable-data'
    $portableProc = Start-Process -FilePath (Join-Path $portableDir 'modn-desktop.exe') `
      -ArgumentList @('--unregister-nxm-handler', '--silent') `
      -WorkingDirectory $portableDir -Wait -PassThru
    Assert-That ($portableProc.ExitCode -eq 0) 'portable modn-desktop.exe --unregister-nxm-handler --silent exits 0'

    $installedDir = Join-Path $work 'installed'
    $env:LOCALAPPDATA = Join-Path $work 'installer-data'
    if ($bucketSource) {
      $env:MODN_MAIN_BUCKET_SOURCE = $bucketSource
    }
    $installProc = Start-Process -FilePath $installerSource `
      -ArgumentList @('/S', "/D=$installedDir") -Wait -PassThru
    Assert-That ($installProc.ExitCode -eq 0) 'NSIS silent installer exits 0'

    foreach ($required in @('modn-desktop.exe', 'modn.exe', 'LICENSE', 'THIRD_PARTY_NOTICES.md', 'uninstall.exe')) {
      Assert-That (Test-Path -LiteralPath (Join-Path $installedDir $required)) `
        "NSIS installation contains $required"
    }
    $instCliHash = (Get-FileHash -LiteralPath (Join-Path $installedDir 'modn.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
    $instDesktopHash = (Get-FileHash -LiteralPath (Join-Path $installedDir 'modn-desktop.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
    Assert-That ($instCliHash -eq $cliHash) 'installed modn.exe sidecar matches released modn.exe'
    Assert-That ($instDesktopHash -eq $desktopHash) 'installed modn-desktop.exe matches released modn-desktop.exe'

    $installedProc = Start-Process -FilePath (Join-Path $installedDir 'modn-desktop.exe') `
      -ArgumentList @('--unregister-nxm-handler', '--silent') `
      -WorkingDirectory $installedDir -Wait -PassThru
    Assert-That ($installedProc.ExitCode -eq 0) 'installed modn-desktop.exe --unregister-nxm-handler --silent exits 0'

    $uninstallExe = Join-Path $installedDir 'uninstall.exe'
    $uninstallProc = Start-Process -FilePath $uninstallExe -ArgumentList '/S' -Wait -PassThru
    Assert-That ($uninstallProc.ExitCode -eq 0) 'NSIS silent uninstaller exits 0'

    $deadline = (Get-Date).AddSeconds(30)
    while ((Get-Date) -lt $deadline) {
      $desktopLeft = Test-Path -LiteralPath (Join-Path $installedDir 'modn-desktop.exe')
      $cliLeft = Test-Path -LiteralPath (Join-Path $installedDir 'modn.exe')
      if (-not $desktopLeft -and -not $cliLeft) { break }
      Start-Sleep -Milliseconds 250
    }
    Assert-That (-not (Test-Path -LiteralPath (Join-Path $installedDir 'modn-desktop.exe'))) `
      'NSIS uninstaller removed modn-desktop.exe'
    Assert-That (-not (Test-Path -LiteralPath (Join-Path $installedDir 'modn.exe'))) `
      'NSIS uninstaller removed modn.exe'
  }
} finally {
  $env:Path = $previousPath
  $env:LOCALAPPDATA = $previousLocalAppData
  $env:MODN_MAIN_BUCKET_SOURCE = $previousBucketSource
  Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host 'desktop release smoke test passed'
