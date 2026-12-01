# Builds Sayzap-Windows-x64-Setup.exe (NSIS, per-user) and Sayzap-Windows-x64-portable.zip.
#   pwsh packaging/windows/package.ps1 [-NoVulkan] [-Out packaging\out]
# Needs: Rust (MSVC), CMake, NSIS (makensis), Git Bash, and (unless -NoVulkan) the Vulkan SDK.
# Signing (optional): WINDOWS_SIGN_PFX_BASE64 + WINDOWS_SIGN_PASSWORD (signtool), or sign in CI
# with Azure Trusted Signing after this script (see RELEASE.md).
#   -StageOnly   build and stage packaging\out\Sayzap, then stop (so CI can sign the binaries)
#   -BundleOnly  make the zip and installer from an existing (signed) stage
param([switch]$NoVulkan, [string]$Out = "packaging\out", [switch]$StageOnly, [switch]$BundleOnly)
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..\..")
$root = (Get-Location).Path
$features = if ($NoVulkan) { "dynamic-backends" } else { "vulkan,dynamic-backends" }

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"').Matches[0].Groups[1].Value
New-Item -ItemType Directory -Force $Out | Out-Null
$stage = Join-Path $Out "Sayzap"

if (-not $BundleOnly) {
Write-Host "==> building (engine features: $features)"
cargo build --release -p sayzap-engine --features $features
if ($LASTEXITCODE) { throw "engine build failed" }
cargo build --release -p sayzap
if ($LASTEXITCODE) { throw "app build failed" }

if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force "$stage\resources", "$stage\licenses" | Out-Null

Copy-Item target\release\sayzap.exe $stage
& bash scripts/stage-engine.sh target/release ($stage -replace '\\', '/')
if ($LASTEXITCODE) { throw "staging the engine failed" }
Copy-Item crates\sayzap\resources\ggml-silero-v6.2.0.bin "$stage\resources\"
Copy-Item THIRD_PARTY_NOTICES.md, packaging\EULA.txt "$stage\licenses\"
python scripts/release/rust-licenses.py --target x86_64-pc-windows-msvc --out "$stage\licenses\RUST_CRATES.md"
if ($LASTEXITCODE) { throw "a dependency's license needs review" }
Copy-Item crates\sayzap-whisper-sys\vendor\whisper.cpp\LICENSE "$stage\licenses\whisper.cpp-LICENSE.txt"
Copy-Item crates\sayzap\assets\fonts\OFL-*.txt "$stage\licenses\"

# The engine's DLLs use the shared MSVC runtime; ship it app-locally (permitted by the
# Visual C++ Redistributable license) so a fresh Windows install doesn't need the redist.
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -property installationPath
$crt = Get-ChildItem -Path "$vs\VC\Redist\MSVC" -Recurse -Filter "vcruntime140.dll" | Where-Object { $_.FullName -match '\\x64\\Microsoft\.VC\d+\.CRT\\' } | Select-Object -First 1
if ($crt) {
  Copy-Item (Join-Path $crt.DirectoryName "*.dll") $stage
  Write-Host "    bundled MSVC runtime from $($crt.DirectoryName)"
} else {
  Write-Warning "MSVC runtime not found; the build will need the VC++ redistributable"
}

# Optional code signing (certificate). Azure Trusted Signing runs as a CI step instead.
if ($env:WINDOWS_SIGN_PFX_BASE64) {
  $pfx = Join-Path $env:RUNNER_TEMP "sign.pfx"
  [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_SIGN_PFX_BASE64))
  $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter signtool.exe | Where-Object { $_.FullName -match 'x64' } | Select-Object -Last 1
  Get-ChildItem $stage -Include *.exe, *.dll -Recurse | ForEach-Object {
    & $signtool.FullName sign /f $pfx /p $env:WINDOWS_SIGN_PASSWORD /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $_.FullName
  }
  Remove-Item $pfx
}
if ($StageOnly) { Write-Host "staged $stage"; exit 0 }
}

Write-Host "==> portable zip"
$zip = Join-Path $Out "Sayzap-Windows-x64-portable.zip"
if (Test-Path $zip) { Remove-Item $zip }
$portable = Join-Path $Out "Sayzap-portable"
if (Test-Path $portable) { Remove-Item -Recurse -Force $portable }
Copy-Item -Recurse $stage $portable
Set-Content -Path "$portable\portable.txt" -Value "Sayzap keeps its settings, history and models in the SayzapData folder next to this file."
Compress-Archive -Path "$portable\*" -DestinationPath $zip
Remove-Item -Recurse -Force $portable

Write-Host "==> installer"
$setup = Join-Path (Resolve-Path $Out).Path "Sayzap-Windows-x64-Setup.exe"
& makensis /V2 "/DVERSION=$version" "/DVERSION_NUM=$(($version -split '-')[0]).0" "/DSRCDIR=$((Resolve-Path $stage).Path)" "/DOUTFILE=$setup" "/DROOT=$root" packaging\windows\installer.nsi
if ($LASTEXITCODE) { throw "makensis failed" }
if ($env:WINDOWS_SIGN_PFX_BASE64) {
  $pfx = Join-Path $env:RUNNER_TEMP "sign.pfx"
  [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_SIGN_PFX_BASE64))
  $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter signtool.exe | Where-Object { $_.FullName -match 'x64' } | Select-Object -Last 1
  & $signtool.FullName sign /f $pfx /p $env:WINDOWS_SIGN_PASSWORD /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $setup
  Remove-Item $pfx
}
Get-ChildItem $Out -Filter "Sayzap-Windows-*" | Format-Table Name, Length
