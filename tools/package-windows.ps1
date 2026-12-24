# package-windows.ps1: build self-contained johjoh executables for Windows.
#
#   pwsh tools/package-windows.ps1
#
# Each exe carries the whole bundle (makerom, bannertool and their runtime
# DLLs, forwarders, apps, art) and unpacks it on first use to
# %LOCALAPPDATA%\johjoh\bundle-<id>\, verified against the manifest compiled
# into the exe. Needs a staged bundle (tools/stage-bundle.ps1) and the dev
# toolchain (tools/dev-env.ps1). On Linux, tools/cross-windows.ps1 builds the
# exes instead, and needs podman and wine.
param([string]$OutDir = "")
$ErrorActionPreference = "Stop"
$johjoh = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if ($IsWindows) { . (Join-Path $PSScriptRoot "dev-env.ps1") }
if (-not (Test-Path (Join-Path $johjoh "bundled\native\windows-x86_64\tools.toml"))) {
  throw "no staged Windows tools; run tools/stage-bundle.ps1 first"
}
$version = (Select-String -Path (Join-Path $johjoh "Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
if (-not $OutDir) { $OutDir = Join-Path $johjoh "dist" }

if ($IsWindows) {
  $built = Join-Path $johjoh "target\release"
  Push-Location $johjoh
  try {
    cargo build --release --locked -p johjoh-cli -p johjoh-gui `
      --features "johjoh-cli/embedded-bundle,johjoh-gui/embedded-bundle"
    if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
  } finally { Pop-Location }
} else {
  $built = & (Join-Path $PSScriptRoot "cross-windows.ps1") | Select-Object -Last 1
}

$name = "johjoh-$version-windows-x86_64"
$stage = Join-Path $OutDir $name
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Copy-Item (Join-Path $built "johjoh-gui.exe") $stage -Force
Copy-Item (Join-Path $built "johjoh.exe") $stage -Force
New-Item -ItemType Directory -Force -Path (Join-Path $stage "licenses") | Out-Null
Copy-Item (Join-Path $johjoh "bundled\licenses\*") (Join-Path $stage "licenses") -Force
Copy-Item (Join-Path $johjoh "packaging\licenses\*") (Join-Path $stage "licenses") -Force
Copy-Item (Join-Path $johjoh "THIRD_PARTY.md") $stage -Force
Copy-Item (Join-Path $johjoh "LICENSE") $stage -Force

$zip = Join-Path $OutDir "$name.zip"
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path (Join-Path $stage "*") -DestinationPath $zip
Get-ChildItem $stage, $zip | Where-Object { -not $_.PSIsContainer } | ForEach-Object {
  "{0,-28} {1,8:N1} MB  {2}" -f $_.Name, ($_.Length / 1MB), (Get-FileHash -Algorithm SHA256 $_.FullName).Hash.ToLower()
}
