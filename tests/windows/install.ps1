# The Windows installer and uninstaller, for real, on the machine this runs on (a CI runner):
# each twice, with study data and Vim settings in place, with the app open, to a later
# version and back, and from a file that is not the installer.
#   tests\windows\install.ps1 <MrForgeFire.msi> <the same app as a later version.msi>
# The app goes where the installer puts it; study data and settings are throwaway folders.
param([Parameter(Mandatory = $true)][string]$Zip, [Parameter(Mandatory = $true)][string]$Next)
$ErrorActionPreference = 'Continue'
$Root = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$Install = Join-Path $Root 'install\InstallWindows.ps1'
$Uninstall = Join-Path $Root 'install\UninstallWindows.ps1'
$Zip = (Resolve-Path -LiteralPath $Zip).Path
$Next = (Resolve-Path -LiteralPath $Next).Path
$Work = Join-Path ([IO.Path]::GetTempPath()) ("forge-install-test-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $Work | Out-Null
$env:FORGE_DATA = Join-Path $Work 'data'
$env:FORGE_LOCAL = Join-Path $Work 'local'
$env:FORGE_KEYRING_SERVICE = 'mr_forge_fire_e2e'
$Dest = Join-Path $env:LOCALAPPDATA 'Programs\mr-forge-fire-app'
$Exe = Join-Path $Dest 'mr_forge_fire.exe'
$Shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Mr. Forge Fire.lnk'
$script:failed = 0

function Check($what, $ok, $detail = '') {
  if ($ok) { Write-Output "ok   $what" } else { $script:failed++; Write-Output "FAIL $what"; if ($detail) { Write-Output "  $detail" } }
}
# One run of a script in a PowerShell of its own, as a person runs it: its exit code and all it printed.
function Run($file, $arguments = @()) {
  $out = (& powershell -NoProfile -NonInteractive -ExecutionPolicy Bypass -File $file @arguments 2>&1 | Out-String)
  return @{ Code = $LASTEXITCODE; Out = $out }
}
function Tree($dir) {
  if (-not (Test-Path -LiteralPath $dir)) { return '' }
  return ((Get-ChildItem -LiteralPath $dir -Recurse -File | Sort-Object FullName | ForEach-Object { (Get-FileHash -LiteralPath $_.FullName).Hash + ' ' + $_.FullName }) -join "`n")
}
function Leftovers { return @(Get-ChildItem -LiteralPath $Dest -Recurse -Force -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -like '*.old-*' }) }
# What Windows Installer has on record for this user under the app's name, with its version.
function OnRecord {
  $found = @()
  $installer = New-Object -ComObject WindowsInstaller.Installer
  $type = $installer.GetType()
  $products = $type.InvokeMember('Products', 'GetProperty', $null, $installer, $null)
  $count = $products.GetType().InvokeMember('Count', 'GetProperty', $null, $products, $null)
  for ($i = 0; $i -lt $count; $i++) {
    $code = [string]$products.GetType().InvokeMember('Item', 'GetProperty', $null, $products, @($i))
    $name = ''
    try { $name = [string]$type.InvokeMember('ProductInfo', 'GetProperty', $null, $installer, @($code, 'InstalledProductName')) } catch { }
    if ($name -eq 'Mr. Forge Fire') {
      $found += [pscustomobject]@{ Code = $code; DisplayVersion = [string]$type.InvokeMember('ProductInfo', 'GetProperty', $null, $installer, @($code, 'VersionString')) }
    }
  }
  return $found
}
function StopApp {
  Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($Dest, [StringComparison]::OrdinalIgnoreCase) } | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 2
}

# Study data and Vim settings that every install and uninstall must leave alone.
New-Item -ItemType Directory -Path (Join-Path $env:FORGE_DATA 'chapters\mine') -Force | Out-Null
New-Item -ItemType Directory -Path $env:FORGE_LOCAL -Force | Out-Null
Set-Content -LiteralPath (Join-Path $env:FORGE_DATA 'chapters\mine\MASTERY.md') -Value '- A topic that every install and uninstall must leave alone?' -Encoding ascii
Set-Content -LiteralPath (Join-Path $env:FORGE_DATA 'vimrc.vim') -Value 'set relativenumber' -Encoding ascii
Set-Content -LiteralPath (Join-Path $env:FORGE_LOCAL 'vimrc') -Value 'set number' -Encoding ascii
$kept = (Tree $env:FORGE_DATA) + (Tree $env:FORGE_LOCAL)
function Mine { return (Tree $env:FORGE_DATA) + (Tree $env:FORGE_LOCAL) }

Write-Output '== nothing installed'
Run $Uninstall | Out-Null
$r = Run $Uninstall
Check 'the uninstaller with nothing installed says so and is harmless' ($r.Code -eq 0 -and $r.Out -match 'not installed here') $r.Out
$r = Run $Install @('-Check')
Check '-Check says so when nothing is installed' ($r.Code -eq 1 -and $r.Out -match 'Not right') $r.Out
$r = Run $Install @('-Help')
Check '-Help works' ($r.Code -eq 0 -and $r.Out -match 'Uninstall') $r.Out
$junk = Join-Path $Work 'junk.msi'; Set-Content -LiteralPath $junk -Value 'junk'
$r = Run $Install @('-From', $junk)
Check 'a file that is not the installer is refused, and nothing is installed' ($r.Code -eq 1 -and $r.Out -match 'nothing was changed' -and -not (Test-Path -LiteralPath $Exe)) $r.Out
$r = Run $Install @('-From', (Join-Path $Work 'missing.msi'))
Check 'an installer that is not there is refused' ($r.Code -eq 1 -and $r.Out -match 'no such file') $r.Out

Write-Output '== install'
$r = Run $Install @('-From', $Zip)
Check 'the installer runs from scratch' ($r.Code -eq 0 -and $r.Out -match 'Installed Mr. Forge Fire') $r.Out
Check 'the app is in place, with its own editor and its uninstaller' ((Test-Path -LiteralPath $Exe) -and (Test-Path -LiteralPath (Join-Path $Dest 'nvim\bin\nvim.exe')) -and (Test-Path -LiteralPath (Join-Path $Dest 'uninstall.ps1')))
Check 'the Start Menu has it' (Test-Path -LiteralPath $Shortcut)
Check 'Windows lists it once under installed apps, for this user' (@(OnRecord).Count -eq 1) ((@(OnRecord) | ForEach-Object DisplayVersion) -join ' ')
$version = (& $Exe --version | Out-String).Trim()
Check "the installed app answers with its version ($version)" ($LASTEXITCODE -eq 0 -and $version -match '^\d+\.\d+\.\d+')
$r = Run $Install @('-Check')
Check '-Check passes' ($r.Code -eq 0 -and $r.Out -match 'is installed and starts') $r.Out
$where = (& $Exe path | Out-String).Trim()
Check 'the installed app works on the study folder it is given' ($where -ieq $env:FORGE_DATA) $where
$first = Tree $Dest
$r = Run $Install @('-From', $Zip)
Check 'the installer runs a second time' ($r.Code -eq 0 -and $r.Out -match 'Installed Mr. Forge Fire') $r.Out
Check 'and ends in the same install, listed once, with nothing set aside left behind' ((Tree $Dest) -eq $first -and @(Leftovers).Count -eq 0 -and @(OnRecord).Count -eq 1) ((Leftovers | ForEach-Object Name) -join ' ')
Check 'study data and Vim settings are byte for byte the same after both' ((Mine) -eq $kept)

Write-Output '== a damaged install is noticed and repaired'
Remove-Item -LiteralPath (Join-Path $Dest 'nvim\bin\nvim.exe') -Force
$r = Run $Install @('-Check')
Check '-Check notices a missing editor' ($r.Code -eq 1 -and $r.Out -match 'editor') $r.Out
Remove-Item -LiteralPath $Shortcut -Force
$r = Run $Install @('-Check')
Check '-Check notices a missing Start Menu shortcut' ($r.Code -eq 1 -and $r.Out -match 'shortcut') $r.Out
Run $Install @('-From', $Zip) | Out-Null
$r = Run $Install @('-Check')
Check 'running the installer again repairs both' ($r.Code -eq 0) $r.Out

Write-Output '== with the app open'
# The open app works on a study folder of its own here: it writes to the one it is given.
$mine = $env:FORGE_DATA, $env:FORGE_LOCAL
$env:FORGE_DATA = Join-Path $Work 'open-data'; $env:FORGE_LOCAL = Join-Path $Work 'open-local'
$app = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Seconds 15
$alive = -not $app.HasExited
Check 'the installed app opens and stays open' $alive
if ($alive) {
  $editors = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith((Join-Path $Dest 'nvim'), [StringComparison]::OrdinalIgnoreCase) })
  Check "it runs its own editor (found $($editors.Count))" ($editors.Count -ge 1)
  $r = Run $Install @('-From', $Zip)
  Check 'an install while it is open is refused, and says to close it' ($r.Code -eq 1 -and $r.Out -match 'is open') $r.Out
  $r = Run $Uninstall
  Check 'an uninstall while it is open is refused, and removes nothing' ($r.Code -eq 1 -and $r.Out -match 'is open' -and (Test-Path -LiteralPath $Exe)) $r.Out
  # The app updating itself runs the installer while it is open: the running copy is moved aside, not overwritten.
  $env:FORGE_UPDATE_RUNNING = '1'
  $r = Run $Install @('-From', $Next)
  Remove-Item Env:FORGE_UPDATE_RUNNING
  Check 'an update to a later version while it is open goes through' ($r.Code -eq 0 -and $r.Out -match 'Installed Mr. Forge Fire 99\.0\.0') $r.Out
  Check 'the open app is still running afterwards' (-not $app.HasExited)
  $stillEditing = @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith((Join-Path $Dest 'nvim'), [StringComparison]::OrdinalIgnoreCase) })
  Check "and so are its editors (found $($stillEditing.Count) of $($editors.Count))" ($stillEditing.Count -eq $editors.Count -and $editors.Count -ge 1) (($stillEditing | ForEach-Object Path) -join ' ')
  Check 'the new copy is in place beside it, and Windows lists the later version only' ((Test-Path -LiteralPath $Exe) -and @(OnRecord).Count -eq 1 -and @(OnRecord)[0].DisplayVersion -eq '99.0.0') ((@(OnRecord) | ForEach-Object DisplayVersion) -join ' ')
  $r = Run $Install @('-Check')
  Check 'and the install passes its check' ($r.Code -eq 0) $r.Out
  Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue
  StopApp
  $r = Run $Install @('-From', $Next)
  Check 'the next install, with the app closed, clears what the update set aside' ($r.Code -eq 0 -and @(Leftovers).Count -eq 0) ($r.Out + ((Leftovers | ForEach-Object Name) -join ' '))
  $again = Start-Process -FilePath $Exe -PassThru
  Start-Sleep -Seconds 10
  Check 'the updated app opens' (-not $again.HasExited)
  Stop-Process -Id $again.Id -Force -ErrorAction SilentlyContinue
  StopApp
}
$env:FORGE_DATA, $env:FORGE_LOCAL = $mine
if (@(OnRecord).Count -ne 1 -or @(OnRecord)[0].DisplayVersion -ne '99.0.0') { Run $Install @('-From', $Next) | Out-Null }
$before = Tree $Dest
$r = Run $Install @('-From', $Zip)
Check 'an older installer over a later version is refused, and says why' ($r.Code -eq 1 -and $r.Out -match 'as it was') $r.Out
Check 'and what was installed is untouched and still passes its check' ((Tree $Dest) -eq $before -and (Run $Install @('-Check')).Code -eq 0 -and @(OnRecord).Count -eq 1)
Check 'study data and Vim settings are still byte for byte the same' ((Mine) -eq $kept)

Write-Output '== uninstall'
$r = Run $Uninstall
Check 'the uninstaller removes the app' ($r.Code -eq 0 -and $r.Out -match 'is uninstalled') $r.Out
Check 'nothing of the app is left: no folder, no shortcut, nothing listed under installed apps' (-not (Test-Path -LiteralPath $Dest) -and -not (Test-Path -LiteralPath $Shortcut) -and @(OnRecord).Count -eq 0)
$r = Run $Uninstall
Check 'a second time it finds nothing and is harmless' ($r.Code -eq 0 -and $r.Out -match 'not installed here') $r.Out
$r = Run $Install @('-Check')
Check '-Check now says it is not installed' ($r.Code -eq 1) $r.Out
Check 'study data and Vim settings are still byte for byte the same' ((Mine) -eq $kept)

Write-Output '== the other ways out'
Run $Install @('-From', $Zip) | Out-Null
$r = Run $Install @('-Uninstall')
Check 'the installer''s own -Uninstall removes it' ($r.Code -eq 0 -and $r.Out -match 'is uninstalled' -and -not (Test-Path -LiteralPath $Dest) -and -not (Test-Path -LiteralPath $Shortcut)) $r.Out
$r = Run $Install @('-Uninstall')
Check 'and twice is harmless' ($r.Code -eq 0 -and $r.Out -match 'not installed here') $r.Out
Run $Install @('-From', $Zip) | Out-Null
# The uninstaller kept with the app, copied out first: it removes the folder it sits in.
$own = Join-Path $Work 'uninstall.ps1'
Copy-Item -LiteralPath (Join-Path $Dest 'uninstall.ps1') -Destination $own
$r = Run $own
Check 'the uninstaller kept with the app does the same' ($r.Code -eq 0 -and $r.Out -match 'is uninstalled' -and -not (Test-Path -LiteralPath $Dest) -and -not (Test-Path -LiteralPath $Shortcut)) $r.Out
Check 'installing again after an uninstall works' ((Run $Install @('-From', $Zip)).Code -eq 0 -and (Run $Install @('-Check')).Code -eq 0)
Run $Uninstall | Out-Null
Check 'study data and Vim settings are byte for byte the same at the end' ((Mine) -eq $kept)

Remove-Item -LiteralPath $Work -Recurse -Force -ErrorAction SilentlyContinue
if ($script:failed -gt 0) { Write-Output "`n$($script:failed) FAILED"; exit 1 }
Write-Output "`ninstall and uninstall on Windows: passed"
