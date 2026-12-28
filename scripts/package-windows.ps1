# Build what a release carries for Windows: the installer (the app, its editor Neovim and
# an uninstaller in one .msi), and the same files as a zip for cargo binstall.
# Results: dist\MrForgeFire.msi and dist\mr-forge-fire-windows-x86_64.zip
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$Root = Split-Path $PSScriptRoot -Parent
$NvimVersion = if ($env:NVIM_VERSION) { $env:NVIM_VERSION } else { 'v0.12.5' }
$Dist = Join-Path $Root 'dist'
$Out = Join-Path $Dist 'mr-forge-fire'

cargo build --release --manifest-path (Join-Path $Root 'Cargo.toml')
if ($LASTEXITCODE -ne 0) { throw 'the build failed' }
if (Test-Path -LiteralPath $Out) { Remove-Item -LiteralPath $Out -Recurse -Force }
New-Item -ItemType Directory -Path $Out -Force | Out-Null
$Target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $Root 'target' }
Copy-Item -LiteralPath (Join-Path $Target 'release\mr_forge_fire.exe') -Destination $Out
Copy-Item -LiteralPath (Join-Path $Root 'install\UninstallWindows.ps1') -Destination (Join-Path $Out 'uninstall.ps1')
Get-ChildItem -LiteralPath (Join-Path $Root 'assets\fonts') -Filter 'OFL-*.txt' | ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination $Out }

# Neovim's official Windows build, unpacked beside the app.
$Cache = Join-Path $Dist "nvim-$NvimVersion-win64.zip"
if (-not (Test-Path -LiteralPath $Cache)) {
  Invoke-WebRequest -UseBasicParsing -Uri "https://github.com/neovim/neovim/releases/download/$NvimVersion/nvim-win64.zip" -OutFile $Cache
}
$Unpacked = Join-Path $Dist 'nvim-unpacked'
if (Test-Path -LiteralPath $Unpacked) { Remove-Item -LiteralPath $Unpacked -Recurse -Force }
Expand-Archive -LiteralPath $Cache -DestinationPath $Unpacked -Force
$Inner = Get-ChildItem -LiteralPath $Unpacked -Directory | Select-Object -First 1
Move-Item -LiteralPath $Inner.FullName -Destination (Join-Path $Out 'nvim')
Remove-Item -LiteralPath $Unpacked -Recurse -Force
if (-not (Test-Path -LiteralPath (Join-Path $Out 'nvim\bin\nvim.exe'))) { throw 'the editor is not in the bundle' }

$Zip = Join-Path $Dist 'mr-forge-fire-windows-x86_64.zip'
if (Test-Path -LiteralPath $Zip) { Remove-Item -LiteralPath $Zip -Force }
Compress-Archive -Path $Out -DestinationPath $Zip

# The installer. The toolset is pinned: later versions need a licence step this build does not take.
if (-not (Get-Command wix -ErrorAction SilentlyContinue)) {
  dotnet tool install --global wix --version 5.0.2
  if ($LASTEXITCODE -ne 0) { throw 'the WiX Toolset could not be installed' }
  $env:PATH = "$env:PATH;$(Join-Path $HOME '.dotnet\tools')"
}
$Version = ([regex]'(?m)^version\s*=\s*"(\d+\.\d+\.\d+)"').Match((Get-Content -Raw -LiteralPath (Join-Path $Root 'Cargo.toml'))).Groups[1].Value
if (-not $Version) { throw 'the version could not be read from Cargo.toml' }
$Msi = Join-Path $Dist 'MrForgeFire.msi'
if (Test-Path -LiteralPath $Msi) { Remove-Item -LiteralPath $Msi -Force }
wix build (Join-Path $Root 'install\windows.wxs') -arch x64 -d "Version=$Version" -d "Source=$Out" -d "Assets=$(Join-Path $Root 'assets')" -pdbtype none -o $Msi
if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $Msi)) { throw 'the installer could not be built' }
# An installer with nothing in it builds without complaint: it has to hold the app and its editor.
if ((Get-Item -LiteralPath $Msi).Length -lt 10MB) { throw "the installer is only $((Get-Item -LiteralPath $Msi).Length) bytes: the app's files are not in it" }
# For the tests: the same app as a later version, to update to.
if ($env:FORGE_TEST_NEXT) {
  $Next = Join-Path $Dist 'MrForgeFire-next.msi'
  wix build (Join-Path $Root 'install\windows.wxs') -arch x64 -d "Version=99.0.0" -d "Source=$Out" -d "Assets=$(Join-Path $Root 'assets')" -pdbtype none -o $Next
  if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $Next)) { throw 'the later installer could not be built' }
}
Write-Output $Msi
Write-Output $Zip
