# Mr. Forge Fire installer for Windows
# Windows 10 and 11, 64-bit. The easy way is to download MrForgeFire.msi from the
# latest release and double-click it; this script does the same without a click,
# and is what the app uses to update itself.
#   install\InstallWindows.ps1                 install or update to the latest release
#   install\InstallWindows.ps1 -Check          is it installed and able to start?
#   install\InstallWindows.ps1 -Uninstall      take it off again
#   install\InstallWindows.ps1 -From <msi>     install from an installer already downloaded
#   install\InstallWindows.ps1 -Build          build the installer from this checkout instead
# One line, nothing downloaded first (in PowerShell or the Command Prompt):
#   powershell -NoProfile -ExecutionPolicy Bypass -Command "irm https://raw.githubusercontent.com/j-barnak/mr_forge_tutor/main/install/InstallWindows.ps1 | iex"
# For this user; no administrator rights. Your study data, settings, Vim settings and
# API key are never touched, by an install, an update or an uninstall. Safe to run again.
param([string]$From = '', [switch]$Check, [switch]$Uninstall, [switch]$Build, [switch]$Help)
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
$Repo = 'j-barnak/mr_forge_tutor'
$Package = 'MrForgeFire.msi'
$Editor = Join-Path $Dest 'nvim\bin\nvim.exe'

function Say($text) { Write-Output $text }
function Stop-WithReason($text) { [Console]::Error.WriteLine("Could not install: $text"); exit 1 }
# What a program prints, or nothing if it did not run. (Through a pipe: PowerShell then
# waits for a windowed program to finish, which it otherwise does not.)
function Get-Answer($file, $arguments) {
  try {
    $out = (& $file @arguments 2>$null | Out-String).Trim()
    if ($LASTEXITCODE -ne 0 -or -not $out) { return $null }
    return $out
  } catch { return $null }
}
function Test-WebView {
  foreach ($key in 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
                   'HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}',
                   'HKCU:\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}') {
    $version = (Get-ItemProperty -Path $key -Name pv -ErrorAction SilentlyContinue).pv
    if ($version -and $version -ne '0.0.0.0') { return $true }
  }
  return $false
}
function Get-ShortcutTarget {
  if (-not (Test-Path -LiteralPath $Shortcut)) { return '' }
  try { return (New-Object -ComObject WScript.Shell).CreateShortcut($Shortcut).TargetPath } catch { return '' }
}
# One property of an installer file (its name, its product code), or nothing if it is not one.
function Get-PackageProperty($path, $name) {
  try {
    $installer = New-Object -ComObject WindowsInstaller.Installer
    $database = $installer.GetType().InvokeMember('OpenDatabase', 'InvokeMethod', $null, $installer, @($path, 0))
    $view = $database.GetType().InvokeMember('OpenView', 'InvokeMethod', $null, $database, @("SELECT ``Value`` FROM ``Property`` WHERE ``Property`` = '$name'"))
    $view.GetType().InvokeMember('Execute', 'InvokeMethod', $null, $view, $null) | Out-Null
    $record = $view.GetType().InvokeMember('Fetch', 'InvokeMethod', $null, $view, $null)
    if ($null -eq $record) { return '' }
    $value = $record.GetType().InvokeMember('StringData', 'GetProperty', $null, $record, 1)
    $view.GetType().InvokeMember('Close', 'InvokeMethod', $null, $view, $null) | Out-Null
    return [string]$value
  } catch { return '' }
}
# Is what is installed whole and able to start? Each thing that is wrong.
function Test-Install {
  $wrong = @()
  if (-not (Test-Path -LiteralPath $Exe)) { $wrong += "the app is not at $Exe" }
  elseif (-not (Get-Answer $Exe @('--version'))) { $wrong += 'the app is there but does not start' }
  if (-not (Test-Path -LiteralPath $Editor)) { $wrong += "the app's editor is not at $Editor" }
  elseif (-not (Get-Answer $Editor @('--version'))) { $wrong += "the app's editor is there but does not start" }
  $target = Get-ShortcutTarget
  if (-not $target) { $wrong += 'the Start Menu shortcut is missing' }
  elseif ($target -ine $Exe) { $wrong += "the Start Menu shortcut starts something else: $target" }
  if (-not (Test-WebView)) { $wrong += 'the Microsoft Edge WebView2 Runtime, which draws the app, is not installed' }
  return $wrong
}

if ($Help) {
  Say 'Install Mr. Forge Fire on Windows 10 or 11, for this user.'
  Say 'Options: -From <msi>, -Build, -Check, -Uninstall. See https://github.com/j-barnak/mr_forge_tutor'
  exit 0
}
if (-not [Environment]::Is64BitOperatingSystem) { Stop-WithReason 'the app is built for 64-bit Windows, and this one is 32-bit.' }
if ([Environment]::OSVersion.Version.Major -lt 10) { Stop-WithReason 'the app needs Windows 10 or 11.' }

if ($Uninstall) {
  if (Test-AppOpen) { [Console]::Error.WriteLine('Could not uninstall: Mr. Forge Fire is open. Close it and run this again; nothing was removed.'); exit 1 }
  try { $found = Remove-App } catch { [Console]::Error.WriteLine("Could not uninstall: $($_.Exception.Message)"); exit 1 }
  Write-Removed $found
  exit 0
}

if ($Check) {
  $wrong = @(Test-Install)
  if ($wrong.Count -eq 0) {
    Say "Mr. Forge Fire $(Get-Answer $Exe @('--version')) is installed and starts."
    if (-not (Get-Command git -ErrorAction SilentlyContinue)) { Say 'Note: Git for Windows is not installed; sync between computers needs it (winget install Git.Git).' }
    exit 0
  }
  foreach ($line in $wrong) { Say "Not right: $line" }
  Say 'Running the installer again repairs it.'
  exit 1
}

$open = Test-AppOpen
if ($open -and -not $env:FORGE_UPDATE_RUNNING) { Stop-WithReason 'Mr. Forge Fire is open. Close it and run this again; nothing was changed.' }

$Work = Join-Path ([IO.Path]::GetTempPath()) ("mr-forge-fire-install-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $Work | Out-Null
$aside = @()
try {
  if ($From) {
    if (-not (Test-Path -LiteralPath $From -PathType Leaf)) { Stop-WithReason "no such file: $From" }
    $Msi = (Resolve-Path -LiteralPath $From).Path
  } elseif ($Build) {
    $Root = if ($PSScriptRoot) { Split-Path $PSScriptRoot -Parent } else { '' }
    if (-not $Root -or -not (Test-Path -LiteralPath (Join-Path $Root 'scripts\package-windows.ps1'))) { Stop-WithReason '-Build needs to run from a checkout of the project.' }
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { Stop-WithReason '-Build needs Rust (https://rustup.rs).' }
    Say 'Building from this checkout (a few minutes)...'
    & (Join-Path $Root 'scripts\package-windows.ps1') | Out-Null
    $Msi = Join-Path $Root "dist\$Package"
    if (-not (Test-Path -LiteralPath $Msi)) { Stop-WithReason 'the build did not produce an installer.' }
  } else {
    Say 'Downloading the latest release'
    $Msi = Join-Path $Work $Package
    try {
      [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
      Invoke-WebRequest -UseBasicParsing -Uri "https://github.com/$Repo/releases/latest/download/$Package" -OutFile $Msi
    } catch { Stop-WithReason "the download failed ($($_.Exception.Message)); check the connection, or use -From <msi> or -Build." }
  }
  # Read before anything installed is touched: it has to be this app's installer.
  if ((Get-PackageProperty $Msi 'ProductName') -ne 'Mr. Forge Fire') { Stop-WithReason "$Msi is not an installer of the app; nothing was changed." }
  $Version = Get-PackageProperty $Msi 'ProductVersion'
  $Code = Get-PackageProperty $Msi 'ProductCode'

  # The part of Windows that draws the app. Windows 11 has it; on Windows 10 it may need installing.
  if (-not (Test-WebView)) {
    Say 'Installing the Microsoft Edge WebView2 Runtime, which draws the app'
    $Setup = Join-Path $Work 'MicrosoftEdgeWebview2Setup.exe'
    try {
      Invoke-WebRequest -UseBasicParsing -Uri 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -OutFile $Setup
      Start-Process -FilePath $Setup -ArgumentList '/silent', '/install' -Wait
    } catch { }
    if (-not (Test-WebView)) { Stop-WithReason 'the Microsoft Edge WebView2 Runtime could not be installed. Install it from https://developer.microsoft.com/microsoft-edge/webview2 and run this again; nothing of the app was changed.' }
  }

  # Copies an earlier update set aside.
  if (Test-Path -LiteralPath $Dest) {
    Get-ChildItem -LiteralPath $Dest -Recurse -Force -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -like '*.old-*' } | ForEach-Object { try { Remove-Item -LiteralPath $_.FullName -Force } catch { } }
  }
  # The app updating itself is open while this runs. A program that is running cannot be
  # replaced, only moved out of the way: it keeps running as it is, and the new one is in
  # its place for the next start.
  if ($open) {
    $stamp = [DateTime]::UtcNow.Ticks
    foreach ($file in $Exe, $Editor) {
      if (Test-Path -LiteralPath $file) {
        $to = "$file.old-$stamp"
        Rename-Item -LiteralPath $file -NewName (Split-Path $to -Leaf)
        $aside += @{ From = $file; To = $to }
      }
    }
  }

  $Log = Join-Path $Work 'install.log'
  $arguments = @('/i', "`"$Msi`"", '/qn', '/norestart', '/l*v', "`"$Log`"", 'MSIRESTARTMANAGERCONTROL=Disable')
  # The very same installer again changes nothing unless told to put every file back.
  if (@(Get-Installed) -contains $Code) { $arguments += @('REINSTALL=ALL', 'REINSTALLMODE=amus') }
  $exit = Invoke-Installer $arguments
  if ($exit -ne 0 -and $exit -ne 3010) {
    # Put back what was moved: an install that cannot finish changes nothing.
    foreach ($moved in $aside) { if ((Test-Path -LiteralPath $moved.To) -and -not (Test-Path -LiteralPath $moved.From)) { Rename-Item -LiteralPath $moved.To -NewName (Split-Path $moved.From -Leaf) } }
    $why = ''
    if (Test-Path -LiteralPath $Log) { $why = (Get-Content -LiteralPath $Log -ErrorAction SilentlyContinue | Select-String -Pattern 'Error \d+\.|-- Error' | Select-Object -Last 1) }
    Stop-WithReason "Windows Installer stopped with code $exit; what was installed is as it was. $why"
  }
  if (-not $open -and (Test-Path -LiteralPath $Dest)) {
    Get-ChildItem -LiteralPath $Dest -Recurse -Force -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -like '*.old-*' } | ForEach-Object { try { Remove-Item -LiteralPath $_.FullName -Force } catch { } }
  }

  $wrong = @(Test-Install)
  if ($wrong.Count -gt 0) { foreach ($line in $wrong) { Say "Not right: $line" }; Stop-WithReason 'the install did not pass its own check.' }
  Say "Installed Mr. Forge Fire $Version"
  Say 'Open "Mr. Forge Fire" from the Start Menu.'
  if (-not (Get-Command git -ErrorAction SilentlyContinue)) { Say 'Sync between computers needs Git for Windows: winget install Git.Git' }
  Say 'To take it off again: Settings > Apps > Mr. Forge Fire > Uninstall.'
} finally {
  Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
}
