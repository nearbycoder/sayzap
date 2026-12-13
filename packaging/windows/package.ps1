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

function Invoke-PfxSign([string[]]$Paths) {
  if (-not $env:WINDOWS_SIGN_PFX_BASE64) { return }
  $signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin" -Recurse -Filter signtool.exe -ErrorAction SilentlyContinue |
    Where-Object { $_.FullName -match 'x64' } | Select-Object -Last 1
  if (-not $signtool) { throw "signtool.exe not found under Windows Kits" }
  $tmpDir = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { $env:TEMP }
  $pfx = Join-Path $tmpDir "sayzap-sign-$PID.pfx"
  try {
    [IO.File]::WriteAllBytes($pfx, [Convert]::FromBase64String($env:WINDOWS_SIGN_PFX_BASE64))
    foreach ($p in $Paths) {
      & $signtool.FullName sign /f $pfx /p $env:WINDOWS_SIGN_PASSWORD /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $p
      if ($LASTEXITCODE) { throw "signtool failed for $p (exit $LASTEXITCODE)" }
    }
  } finally {
    if (Test-Path $pfx) { Remove-Item -Force -ErrorAction SilentlyContinue $pfx }
  }
}

if (-not $BundleOnly) {
Write-Host "==> building (engine features: $features)"
cargo build --release -p sayzap-engine --features $features
if ($LASTEXITCODE) { throw "engine build failed" }
cargo build --release -p sayzap
if ($LASTEXITCODE) { throw "app build failed" }

if (Test-Path $stage) { Remove-Item -Recurse -Force $stage }
New-Item -ItemType Directory -Force "$stage\resources", "$stage\licenses" | Out-Null

Copy-Item target\release\sayzap.exe $stage
& bash scripts/stage-engine.sh --require-dynamic target/release ($stage -replace '\\', '/')
if ($LASTEXITCODE) { throw "staging the engine failed" }
Copy-Item crates\sayzap\resources\ggml-silero-v6.2.0.bin "$stage\resources\"
Copy-Item THIRD_PARTY_NOTICES.md, LICENSE "$stage\licenses\"
python scripts/release/rust-licenses.py --target x86_64-pc-windows-msvc --out "$stage\licenses\RUST_CRATES.md"
if ($LASTEXITCODE) { throw "a dependency's license needs review" }
Copy-Item crates\sayzap-whisper-sys\vendor\whisper.cpp\LICENSE "$stage\licenses\whisper.cpp-LICENSE.txt"
Copy-Item crates\sayzap\assets\fonts\OFL-*.txt "$stage\licenses\"

# The engine's DLLs use the shared MSVC runtime; ship it app-locally (permitted by the
# Visual C++ Redistributable license) so a fresh Windows install doesn't need the redist.
$vs = & "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe" -latest -property installationPath
# The runtime must be at least as new as the toolset that built the binaries (an older msvcp140.dll
# next to the exe wins over the system's and breaks startup), so take the version Visual Studio
# declares as its default redist, else the newest one; never the OneCore variants.
$crtDir = $null
$defaultVer = Get-Content "$vs\VC\Auxiliary\Build\Microsoft.VCRedistVersion.default.txt" -ErrorAction SilentlyContinue | Select-Object -First 1
if ($defaultVer) {
  $crtDir = Get-ChildItem "$vs\VC\Redist\MSVC\$($defaultVer.Trim())\x64" -Directory -Filter "Microsoft.VC*.CRT" -ErrorAction SilentlyContinue | Select-Object -First 1
}
if (-not $crtDir) {
  $crtDir = Get-ChildItem "$vs\VC\Redist\MSVC" -Directory | Where-Object { $_.Name -match '^\d+\.\d+\.\d+$' } |
    Sort-Object { [version]$_.Name } -Descending |
    ForEach-Object { Get-ChildItem (Join-Path $_.FullName "x64") -Directory -Filter "Microsoft.VC*.CRT" -ErrorAction SilentlyContinue } |
    Select-Object -First 1
}
if ($crtDir) {
  Copy-Item (Join-Path $crtDir.FullName "*.dll") $stage
  Write-Host "    bundled MSVC runtime from $($crtDir.FullName)"
} else {
  Write-Warning "MSVC runtime not found; the build will need the VC++ redistributable"
}

# Optional code signing (certificate). Azure Trusted Signing runs as a CI step instead.
if ($env:WINDOWS_SIGN_PFX_BASE64) {
  $bins = Get-ChildItem $stage -Include *.exe, *.dll -Recurse | ForEach-Object { $_.FullName }
  Invoke-PfxSign $bins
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
Invoke-PfxSign @($setup)
Get-ChildItem $Out -Filter "Sayzap-Windows-*" | Format-Table Name, Length
