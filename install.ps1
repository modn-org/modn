[CmdletBinding()]
param(
  [string] $InstallDir = (Join-Path $env:LOCALAPPDATA 'modn\bin'),
  [string] $ReleaseBase = 'https://github.com/modn-org/modn/releases/latest/download',
  [switch] $NoModifyPath,
  [switch] $CliOnly,
  [switch] $NoShortcut,
  [string] $ShortcutDir = [Environment]::GetFolderPath('Programs')
)

$ErrorActionPreference = 'Stop'
function Add-ModnUserPath([string] $RegistryKeyPath, [string] $InstallDir) {
  if (-not $RegistryKeyPath.StartsWith('HKCU:\', [StringComparison]::OrdinalIgnoreCase)) {
    throw 'PATH registry key must be under HKCU.'
  }
  $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($RegistryKeyPath.Substring(6), $true)
  if ($null -eq $key) { throw 'PATH registry key does not exist.' }
  try {
    $userPath = $key.GetValue('Path', '', [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    $normalized = $InstallDir.TrimEnd('\')
    foreach ($entry in ($userPath -split ';')) {
      if ($entry.TrimEnd('\') -ieq $normalized -or
          [Environment]::ExpandEnvironmentVariables($entry).TrimEnd('\') -ieq $normalized) {
        return
      }
    }
    $kind = [Microsoft.Win32.RegistryValueKind]::ExpandString
    if ($key.GetValueNames() -icontains 'Path') { $kind = $key.GetValueKind('Path') }
    $separator = ''
    if ($userPath.Length -gt 0 -and -not $userPath.EndsWith(';')) { $separator = ';' }
    $key.SetValue('Path', ($userPath + $separator + $InstallDir), $kind)
  } finally { $key.Dispose() }
  if (-not ('Modn.EnvironmentBroadcast' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
namespace Modn {
    public static class EnvironmentBroadcast {
        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        public static extern IntPtr SendMessageTimeout(
            IntPtr window, uint message, UIntPtr wParam, string lParam,
            uint flags, uint timeout, out UIntPtr result);
    }
}
'@
  }
  $result = [UIntPtr]::Zero
  [void] [Modn.EnvironmentBroadcast]::SendMessageTimeout(
    [IntPtr] 0xffff, 0x001a, [UIntPtr]::Zero, 'Environment', 2, 5000, [ref] $result)
  $processSeparator = ''
  if ($env:Path -and -not $env:Path.EndsWith(';')) { $processSeparator = ';' }
  $env:Path = $env:Path + $processSeparator + $InstallDir
  Write-Host "Added $InstallDir to the user PATH."
}

$local = Test-Path -LiteralPath $ReleaseBase -PathType Container
if (-not $local) {
  $uri = $null
  if (-not [Uri]::TryCreate($ReleaseBase, [UriKind]::Absolute, [ref] $uri) -or $uri.Scheme -ne 'https') {
    throw 'ReleaseBase must be an HTTPS URL or an existing local directory.'
  }
}
$binaries = if ($CliOnly) { @('modn.exe') } else { @('modn-desktop.exe', 'modn.exe') }
$work = Join-Path ([IO.Path]::GetTempPath()) ("modn-install-" + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
try {
  foreach ($name in $binaries) {
    foreach ($file in @($name, "$name.sha256")) {
      $destination = Join-Path $work $file
      if ($local) { Copy-Item -LiteralPath (Join-Path $ReleaseBase $file) -Destination $destination }
      else { Invoke-WebRequest -Uri ($ReleaseBase.TrimEnd('/') + '/' + $file) -OutFile $destination -UseBasicParsing }
    }
    $checksum = Get-Content -LiteralPath (Join-Path $work "$name.sha256") -Raw
    if ($checksum -cnotmatch '^([0-9a-f]{64})(?:\s+\S+)?\s*$') { throw "Invalid $name.sha256." }
    $expected = $Matches[1]
    $binary = Join-Path $work $name
    if ((Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant() -cne $expected) {
      throw "$name SHA-256 mismatch; installation was not changed."
    }
  }
  $InstallDir = [IO.Path]::GetFullPath($InstallDir)
  New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
  $replaced = [System.Collections.Generic.List[hashtable]]::new()
  try {
    foreach ($name in $binaries) {
      $binary = Join-Path $work $name
      $target = Join-Path $InstallDir $name
      $staged = Join-Path $InstallDir ('.' + $name + '-' + [guid]::NewGuid().ToString('N') + '.tmp')
      $backup = $null
      $hadTarget = Test-Path -LiteralPath $target
      try {
        Copy-Item -LiteralPath $binary -Destination $staged
        if ($hadTarget) {
          $backup = Join-Path $work ($name + '.previous')
          [IO.File]::Replace($staged, $target, $backup)
        }
        else { [IO.File]::Move($staged, $target) }
        $replaced.Add(@{ Target = $target; Backup = $backup; HadTarget = $hadTarget })
      } catch {
        if ($name -eq 'modn-desktop.exe') {
          throw "Could not replace $target ($($_.Exception.Message)). Close Modn Desktop and run install.ps1 again."
        }
        throw
      } finally { if (Test-Path -LiteralPath $staged) { Remove-Item -LiteralPath $staged -Force } }
      Write-Host "Installed $name to $target"
    }
  } catch {
    for ($i = $replaced.Count - 1; $i -ge 0; $i--) {
      $entry = $replaced[$i]
      if ($entry.HadTarget -and (Test-Path -LiteralPath $entry.Backup)) {
        [IO.File]::Copy($entry.Backup, $entry.Target, $true)
      } elseif (-not $entry.HadTarget -and (Test-Path -LiteralPath $entry.Target)) {
        Remove-Item -LiteralPath $entry.Target -Force -ErrorAction SilentlyContinue
      }
    }
    throw
  }
  if (-not $CliOnly -and -not $NoShortcut -and $ShortcutDir) {
    $desktopTarget = Join-Path $InstallDir 'modn-desktop.exe'
    $ShortcutDir = [IO.Path]::GetFullPath($ShortcutDir)
    New-Item -ItemType Directory -Path $ShortcutDir -Force | Out-Null
    $shortcutPath = Join-Path $ShortcutDir 'Modn.lnk'
    $shell = New-Object -ComObject WScript.Shell
    try {
      $shortcut = $shell.CreateShortcut($shortcutPath)
      $shortcut.TargetPath = $desktopTarget
      $shortcut.WorkingDirectory = $InstallDir
      $shortcut.IconLocation = "$desktopTarget,0"
      $shortcut.Description = 'Modn mod manager'
      $shortcut.Save()
    } finally {
      [void] [Runtime.InteropServices.Marshal]::ReleaseComObject($shell)
    }
    Write-Host "Created Start Menu shortcut $shortcutPath"
  }
  if (-not $NoModifyPath) {
    Add-ModnUserPath -RegistryKeyPath 'HKCU:\Environment' -InstallDir $InstallDir
  }
  $cliTarget = Join-Path $InstallDir 'modn.exe'
  $previousSource = $env:MODN_MAIN_BUCKET_SOURCE
  try {
    if ($local) { $env:MODN_MAIN_BUCKET_SOURCE = (Resolve-Path -LiteralPath (Join-Path $ReleaseBase 'main-bucket.zip')).Path }
    & $cliTarget bucket update
    if ($LASTEXITCODE -ne 0) { throw "modn bucket update failed with exit code $LASTEXITCODE." }
  } finally { $env:MODN_MAIN_BUCKET_SOURCE = $previousSource }
  Write-Host 'Run modn search to discover packages. Open a new terminal if PATH changed.'
} finally { Remove-Item -LiteralPath $work -Recurse -Force }
