[CmdletBinding()]
param(
  [string] $DesktopBinary
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
$work = Join-Path ([IO.Path]::GetTempPath()) ("modn-install-smoke-" + [guid]::NewGuid().ToString('N'))
$previousData = $env:LOCALAPPDATA
$previousSource = $env:MODN_MAIN_BUCKET_SOURCE
$previousTestKey = $env:MODN_TEST_MAIN_BUCKET_PUBLIC_KEY
$previousPath = $env:Path
$registryPath = 'HKCU:\Software\modn-install-smoke-' + [guid]::NewGuid().ToString('N')
$environmentKey = Join-Path $registryPath 'Environment'
$checks = 0
function Assert-That([bool] $Condition, [string] $Message) {
  if (-not $Condition) { throw "smoke test failed: $Message" }
  $script:checks++
  Write-Host "ok: $Message"
}
try {
  New-Item -ItemType Directory -Path $work | Out-Null
  $assets = Join-Path $work 'assets'
  $cliOnlyAssets = Join-Path $work 'assets-cli-only'
  $install = Join-Path $work 'bin'
  $programs = Join-Path $work 'programs'
  $script = Join-Path $root 'install.ps1'
  $tokens = $null
  $parseErrors = $null
  $ast = [Management.Automation.Language.Parser]::ParseFile($script, [ref] $tokens, [ref] $parseErrors)
  if ($parseErrors.Count) { throw 'Installer parsing failed' }
  $pathFunction = $ast.Find({ param($node) $node -is [Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Add-ModnUserPath' }, $false)
  . ([scriptblock]::Create($pathFunction.Extent.Text))
  New-Item -Path $environmentKey -Force | Out-Null
  $originalPath = '%SystemRoot%\system32;;C:\Keep Me;%USERPROFILE%\bin'
  New-ItemProperty -LiteralPath $environmentKey -Name Path -Value $originalPath -PropertyType ExpandString | Out-Null
  Add-ModnUserPath -RegistryKeyPath $environmentKey -InstallDir $install
  $key = Get-Item -LiteralPath $environmentKey
  try {
    $firstPath = $key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    Assert-That ($firstPath -ceq "$originalPath;$install") 'PATH preserves raw variables, empty entries and order'
    Add-ModnUserPath -RegistryKeyPath $environmentKey -InstallDir $install
    Assert-That ($key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) -ceq $firstPath) 'PATH second run changes nothing'
    Assert-That ($key.GetValueKind('Path') -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) 'PATH retains ExpandString kind'
  } finally { $key.Dispose() }
  $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($environmentKey.Substring(6), $true)
  try {
    $key.SetValue('Path', 'C:\Keep Me;;', [Microsoft.Win32.RegistryValueKind]::String)
    Add-ModnUserPath -RegistryKeyPath $environmentKey -InstallDir $install
    Assert-That ($key.GetValue('Path') -ceq "C:\Keep Me;;$install") 'PATH reuses trailing separator'
    Assert-That ($key.GetValueKind('Path') -eq [Microsoft.Win32.RegistryValueKind]::String) 'PATH retains String kind'
    $key.DeleteValue('Path')
    Add-ModnUserPath -RegistryKeyPath $environmentKey -InstallDir $install
    Assert-That ($key.GetValue('Path') -ceq $install) 'missing PATH starts with install directory'
    Assert-That ($key.GetValueKind('Path') -eq [Microsoft.Win32.RegistryValueKind]::ExpandString) 'missing PATH becomes ExpandString'
    $rawDuplicate = $install.ToUpperInvariant() + '\'
    $key.SetValue('Path', $rawDuplicate, [Microsoft.Win32.RegistryValueKind]::String)
    Add-ModnUserPath -RegistryKeyPath $environmentKey -InstallDir $install
    Assert-That ($key.GetValue('Path') -ceq $rawDuplicate) 'raw duplicate ignores case and trailing backslash'
    Assert-That ($key.GetValueKind('Path') -eq [Microsoft.Win32.RegistryValueKind]::String) 'raw duplicate preserves value kind'
    $expandedDuplicate = '%USERPROFILE%\modn-smoke-bin\'
    $key.SetValue('Path', $expandedDuplicate, [Microsoft.Win32.RegistryValueKind]::ExpandString)
    Add-ModnUserPath -RegistryKeyPath $environmentKey -InstallDir (Join-Path $env:USERPROFILE 'modn-smoke-bin')
    Assert-That ($key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) -ceq $expandedDuplicate) 'expanded duplicate preserves raw PATH'
    $key.SetValue('Path', '', [Microsoft.Win32.RegistryValueKind]::String)
    Add-ModnUserPath -RegistryKeyPath $environmentKey -InstallDir $install
    Assert-That ($key.GetValue('Path') -ceq $install) 'empty PATH has no leading separator'
    Assert-That (($env:Path -split ';') -contains $install) 'current process PATH includes install directory'
  } finally { $key.Dispose() }

  New-Item -ItemType Directory -Path $assets | Out-Null
  New-Item -ItemType Directory -Path $cliOnlyAssets | Out-Null
  cargo build --release --locked -p modn-cli --features modn-core/test-main-key --target-dir target/install-smoke
  if ($LASTEXITCODE -ne 0) { throw 'cargo build failed for modn-cli' }
  Copy-Item (Join-Path $root 'target/install-smoke/release/modn.exe') (Join-Path $assets 'modn.exe')
  $hash = (Get-FileHash (Join-Path $assets 'modn.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
  [IO.File]::WriteAllText((Join-Path $assets 'modn.exe.sha256'), "$hash *modn.exe`n")

  $desktopSource = if ($DesktopBinary) {
    (Resolve-Path -LiteralPath $DesktopBinary).Path
  } else {
    cargo build --release --locked -p modn-desktop --target-dir target/install-smoke
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed for modn-desktop' }
    (Join-Path $root 'target/install-smoke/release/modn-desktop.exe')
  }
  Copy-Item -LiteralPath $desktopSource -Destination (Join-Path $assets 'modn-desktop.exe')
  $desktopHash = (Get-FileHash (Join-Path $assets 'modn-desktop.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
  [IO.File]::WriteAllText((Join-Path $assets 'modn-desktop.exe.sha256'), "$desktopHash *modn-desktop.exe`n")

  $bucketZip = Join-Path $assets 'main-bucket.zip'
  python (Join-Path $root 'buckets/main/.github/scripts/pack.py') (Join-Path $root 'buckets/main') $bucketZip
  if ($LASTEXITCODE -ne 0) { throw 'bucket packing failed' }
  $extracted = Join-Path $work 'bucket'
  Expand-Archive -LiteralPath $bucketZip -DestinationPath $extracted
  $publicKey = Join-Path $assets 'main-bucket.pub'
  cargo run --quiet --locked -p modn-core --example sign_catalog -- $extracted "$bucketZip.minisig" $publicKey
  if ($LASTEXITCODE -ne 0) { throw 'bucket signing failed' }

  foreach ($item in @('modn.exe', 'modn.exe.sha256', 'main-bucket.zip', 'main-bucket.zip.minisig')) {
    Copy-Item -LiteralPath (Join-Path $assets $item) -Destination (Join-Path $cliOnlyAssets $item)
  }

  $env:MODN_TEST_MAIN_BUCKET_PUBLIC_KEY = (Get-Content -LiteralPath $publicKey -Raw).Trim()
  $env:LOCALAPPDATA = Join-Path $work 'data'
  $env:MODN_MAIN_BUCKET_SOURCE = $null

  & $script -ReleaseBase $assets -InstallDir $install -ShortcutDir $programs -NoModifyPath
  $exe = Join-Path $install 'modn.exe'
  $desktopExe = Join-Path $install 'modn-desktop.exe'
  $shortcutPath = Join-Path $programs 'Modn.lnk'
  Assert-That (Test-Path -LiteralPath $exe) 'installed modn.exe exists'
  Assert-That (Test-Path -LiteralPath $desktopExe) 'installed modn-desktop.exe exists'
  Assert-That (Test-Path -LiteralPath $shortcutPath) 'installed Start Menu shortcut exists'

  $shell = New-Object -ComObject WScript.Shell
  try {
    $shortcut = $shell.CreateShortcut($shortcutPath)
    Assert-That ($shortcut.TargetPath -ieq $desktopExe) 'shortcut targets installed modn-desktop.exe'
    Assert-That ($shortcut.WorkingDirectory -ieq [IO.Path]::GetFullPath($install)) 'shortcut working directory matches install directory'
  } finally {
    [void] [Runtime.InteropServices.Marshal]::ReleaseComObject($shell)
  }

  $search = & $exe --json --game cyberpunk-2077 search | ConvertFrom-Json
  Assert-That ($LASTEXITCODE -eq 0 -and @($search | Where-Object { $_.id -eq 'red4ext' -and $_.bucket -eq 'main' }).Count -eq 1) 'search lists main/red4ext'

  & $script -ReleaseBase $assets -InstallDir $install -ShortcutDir $programs -NoModifyPath
  Assert-That ((Get-FileHash $exe -Algorithm SHA256).Hash -eq $hash) 'reinstall preserves modn.exe'
  Assert-That ((Get-FileHash $desktopExe -Algorithm SHA256).Hash -eq $desktopHash) 'reinstall preserves modn-desktop.exe'

  [IO.File]::WriteAllText((Join-Path $assets 'modn.exe.sha256'), ('0' * 64))
  $failed = $false
  try { & $script -ReleaseBase $assets -InstallDir $install -ShortcutDir $programs -NoModifyPath } catch { $failed = $true }
  Assert-That $failed 'tampered modn.exe checksum fails'
  Assert-That ((Get-FileHash $exe -Algorithm SHA256).Hash -eq $hash) 'tampered modn.exe checksum leaves modn.exe unchanged'
  Assert-That ((Get-FileHash $desktopExe -Algorithm SHA256).Hash -eq $desktopHash) 'tampered modn.exe checksum leaves modn-desktop.exe unchanged'

  [IO.File]::WriteAllText((Join-Path $assets 'modn.exe.sha256'), "$hash *modn.exe`n")
  [IO.File]::WriteAllText((Join-Path $assets 'modn-desktop.exe.sha256'), ('0' * 64))
  $failed = $false
  try { & $script -ReleaseBase $assets -InstallDir $install -ShortcutDir $programs -NoModifyPath } catch { $failed = $true }
  Assert-That $failed 'tampered modn-desktop.exe checksum fails'
  Assert-That ((Get-FileHash $exe -Algorithm SHA256).Hash -eq $hash) 'tampered modn-desktop.exe checksum leaves modn.exe unchanged'
  Assert-That ((Get-FileHash $desktopExe -Algorithm SHA256).Hash -eq $desktopHash) 'tampered modn-desktop.exe checksum leaves modn-desktop.exe unchanged'

  [IO.File]::WriteAllText((Join-Path $assets 'modn.exe.sha256'), "$hash *modn.exe`n")
  [IO.File]::WriteAllText((Join-Path $assets 'modn-desktop.exe.sha256'), "$desktopHash *modn-desktop.exe`n")

  $lockedCliAssets = Join-Path $work 'assets-locked-cli'
  Copy-Item -LiteralPath $assets -Destination $lockedCliAssets -Recurse
  $cliUpdateBytes = [IO.File]::ReadAllBytes((Join-Path $lockedCliAssets 'modn.exe')) + [byte[]](0x0a)
  [IO.File]::WriteAllBytes((Join-Path $lockedCliAssets 'modn.exe'), $cliUpdateBytes)
  $updatedCliHash = (Get-FileHash (Join-Path $lockedCliAssets 'modn.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
  [IO.File]::WriteAllText((Join-Path $lockedCliAssets 'modn.exe.sha256'), "$updatedCliHash *modn.exe`n")
  $desktopLock = [IO.File]::Open($desktopExe, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
  $failed = $false
  try {
    & $script -ReleaseBase $lockedCliAssets -InstallDir $install -ShortcutDir $programs -NoModifyPath
  } catch {
    $failed = $true
  } finally {
    $desktopLock.Dispose()
  }
  Assert-That $failed 'locked modn-desktop.exe aborts before replacing modn.exe'
  Assert-That ((Get-FileHash $exe -Algorithm SHA256).Hash -eq $hash) 'locked modn-desktop.exe keeps original modn.exe'
  Assert-That ((Get-FileHash $desktopExe -Algorithm SHA256).Hash -eq $desktopHash) 'locked modn-desktop.exe keeps original modn-desktop.exe'

  $lockedDesktopAssets = Join-Path $work 'assets-locked-desktop'
  Copy-Item -LiteralPath $assets -Destination $lockedDesktopAssets -Recurse
  $desktopUpdateBytes = [IO.File]::ReadAllBytes((Join-Path $lockedDesktopAssets 'modn-desktop.exe')) + [byte[]](0x0a)
  [IO.File]::WriteAllBytes((Join-Path $lockedDesktopAssets 'modn-desktop.exe'), $desktopUpdateBytes)
  $updatedDesktopHash = (Get-FileHash (Join-Path $lockedDesktopAssets 'modn-desktop.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
  [IO.File]::WriteAllText((Join-Path $lockedDesktopAssets 'modn-desktop.exe.sha256'), "$updatedDesktopHash *modn-desktop.exe`n")
  $cliLock = [IO.File]::Open($exe, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
  $failed = $false
  try {
    & $script -ReleaseBase $lockedDesktopAssets -InstallDir $install -ShortcutDir $programs -NoModifyPath
  } catch {
    $failed = $true
  } finally {
    $cliLock.Dispose()
  }
  Assert-That $failed 'locked modn.exe aborts replacement'
  Assert-That ((Get-FileHash $exe -Algorithm SHA256).Hash -eq $hash) 'locked modn.exe keeps original modn.exe'
  Assert-That ((Get-FileHash $desktopExe -Algorithm SHA256).Hash -eq $desktopHash) 'locked modn.exe rolls back modn-desktop.exe'

  $cliInstall = Join-Path $work 'bin-cli-only'
  $cliPrograms = Join-Path $work 'programs-cli-only'
  & $script -ReleaseBase $cliOnlyAssets -InstallDir $cliInstall -ShortcutDir $cliPrograms -CliOnly -NoModifyPath
  Assert-That (Test-Path -LiteralPath (Join-Path $cliInstall 'modn.exe')) '-CliOnly installs modn.exe'
  Assert-That (-not (Test-Path -LiteralPath (Join-Path $cliInstall 'modn-desktop.exe'))) '-CliOnly skips modn-desktop.exe'
  Assert-That (-not (Test-Path -LiteralPath (Join-Path $cliPrograms 'Modn.lnk'))) '-CliOnly creates no shortcut'

  Write-Host "Passed $checks assertions."
} finally {
  $env:LOCALAPPDATA = $previousData
  $env:MODN_MAIN_BUCKET_SOURCE = $previousSource
  $env:MODN_TEST_MAIN_BUCKET_PUBLIC_KEY = $previousTestKey
  $env:Path = $previousPath
  if (Test-Path -LiteralPath $registryPath) { Remove-Item -LiteralPath $registryPath -Recurse -Force }
  if (Test-Path -LiteralPath $work) { Remove-Item -LiteralPath $work -Recurse -Force }
}
