# Mr. Forge Fire uninstaller for Windows
# Takes off this computer what the installer put there: the app with its editor and
# its Start Menu entry, and nothing else. Safe to run twice. (Removing "Mr. Forge Fire"
# under Settings > Apps does the same.)
#   install\UninstallWindows.ps1
# One line, nothing downloaded first (in PowerShell or the Command Prompt):
#   powershell -NoProfile -ExecutionPolicy Bypass -Command "irm https://raw.githubusercontent.com/j-barnak/mr_forge_tutor/main/install/UninstallWindows.ps1 | iex"
# Your study data, settings, Vim settings and API key are never touched; installing
# again picks them up.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Dest = Join-Path $env:LOCALAPPDATA 'Programs\mr-forge-fire-app'
$Shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Mr. Forge Fire.lnk'
$Exe = Join-Path $Dest 'mr_forge_fire.exe'

# The app, open from the place it is installed in.
function Test-AppOpen {
  return @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and ($_.Path -ieq $Exe) }).Count -gt 0
}
# What Windows Installer has on record for this user under the app's name: the product codes.
function Get-Installed {
  $codes = @()
  try {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $type = $installer.GetType()
    $products = $type.InvokeMember('Products', 'GetProperty', $null, $installer, $null)
    $count = $products.GetType().InvokeMember('Count', 'GetProperty', $null, $products, $null)
    for ($i = 0; $i -lt $count; $i++) {
      $code = [string]$products.GetType().InvokeMember('Item', 'GetProperty', $null, $products, @($i))
      $name = ''
      foreach ($property in 'InstalledProductName', 'ProductName') {
        if (-not $name) { try { $name = [string]$type.InvokeMember('ProductInfo', 'GetProperty', $null, $installer, @($code, $property)) } catch { } }
      }
      if ($name -eq 'Mr. Forge Fire') { $codes += $code }
    }
  } catch { }
  return $codes
}
# One run of Windows Installer, without windows: its exit code. 0 and 3010 are success.
function Invoke-Installer($arguments) {
  $run = Start-Process -FilePath 'msiexec.exe' -ArgumentList $arguments -Wait -PassThru
  return $run.ExitCode
}
# Take the app off: what Windows installed, then anything an update set aside, then a
# shortcut left by an earlier kind of install. Returns whether anything was there.
function Remove-App {
  $found = $false
  foreach ($code in @(Get-Installed)) {
    $found = $true
    $exit = Invoke-Installer @('/x', $code, '/qn', '/norestart')
    if ($exit -ne 0 -and $exit -ne 3010 -and $exit -ne 1605) { throw "Windows Installer could not remove the app (code $exit)." }
  }
  if (Test-Path -LiteralPath $Dest) { $found = $true; Remove-Item -LiteralPath $Dest -Recurse -Force }
  if (Test-Path -LiteralPath $Shortcut) {
    $target = ''
    try { $target = (New-Object -ComObject WScript.Shell).CreateShortcut($Shortcut).TargetPath } catch { }
    if (-not $target -or ($target -ieq $Exe) -or -not (Test-Path -LiteralPath $target)) { $found = $true; Remove-Item -LiteralPath $Shortcut -Force }
  }
  return $found
}
function Write-Removed($found) {
  if ($found) { Write-Output 'Mr. Forge Fire is uninstalled.' } else { Write-Output 'Mr. Forge Fire is not installed here; nothing to remove.' }
  $cargo = Join-Path $HOME '.cargo\bin\mr_forge_fire.exe'
  if (Test-Path -LiteralPath $cargo) { Write-Output "A copy installed with cargo is still at $cargo (cargo uninstall mr_forge_fire removes it)." }
  Write-Output 'Your study data, settings and API key are as they were. Installing again picks them up.'
}

if (Test-AppOpen) { [Console]::Error.WriteLine('Could not uninstall: Mr. Forge Fire is open. Close it and run this again; nothing was removed.'); exit 1 }
try { $found = Remove-App } catch { [Console]::Error.WriteLine("Could not uninstall: $($_.Exception.Message)"); exit 1 }
Write-Removed $found
