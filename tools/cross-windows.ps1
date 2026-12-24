#Requires -Version 7.4

<#
.SYNOPSIS
    Builds the Windows programs on Linux.
.DESCRIPTION
    Compiles johjoh-gui.exe and johjoh.exe, with the bundle inside, in a
    container with MinGW-w64. Needs podman, wine, and a staged bundle with the
    Windows tools (tools/stage-bundle.ps1).

    GPUI only compiles its shaders on a Windows host. This does it first, with
    Microsoft's own compiler library under Wine, and hands GPUI the result.

    tools/package-windows.ps1 calls this on Linux; run that for a release zip.
.PARAMETER SilvestrisMirror
    A local bare Git repository to read Silvestris from instead of GitHub.
.EXAMPLE
    pwsh -NoProfile -File tools/cross-windows.ps1
.OUTPUTS
    The directory holding the two programs.
#>
[CmdletBinding()]
param(
    [string]$SilvestrisMirror = $env:JOHJOH_SILVESTRIS_MIRROR
)

Set-StrictMode -Version 3.0
$ErrorActionPreference = 'Stop'

$Triple = 'x86_64-pc-windows-gnu'
$Image = 'localhost/johjoh-windows-cross'
$CompilerUrl = 'https://raw.githubusercontent.com/mozilla/fxc2/807d26f4e4e9e9d0d0d6c1e05493b28eafb20e91/dll/d3dcompiler_47.dll'
$CompilerHash = '4432bbd1a390874f3f0a503d45cc48d346abc3a8c0213c289f4b615bf0ee84f3'

$Root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
$Recipe = Join-Path $PSScriptRoot 'windows-cross'
$CargoHome = $env:CARGO_HOME ? $env:CARGO_HOME : (Join-Path $HOME '.cargo')
$Target = $env:CARGO_TARGET_DIR ? $env:CARGO_TARGET_DIR : (Join-Path $Root 'target')
$Work = Join-Path $Target 'windows-cross'

function Invoke-Native {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Program,

        [Parameter(Mandatory)]
        [string[]]$Arguments
    )

    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) {
        throw "$Program failed with exit code $LASTEXITCODE."
    }
}

function Get-GpuiWindowsDirectory {
    [CmdletBinding()]
    [OutputType([string])]
    param()

    $Json = Invoke-Native -Program 'cargo' -Arguments @(
        'metadata', '--format-version', '1', '--locked', '--manifest-path', (Join-Path $Root 'Cargo.toml')
    )
    $Package = @(($Json | ConvertFrom-Json -Depth 64).packages | Where-Object name -EQ 'gpui_windows')
    if ($Package.Count -ne 1) {
        throw "Expected one gpui_windows package, found $($Package.Count)."
    }
    Split-Path -Path $Package[0].manifest_path
}

function Get-ShaderCompiler {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$Directory
    )

    $Library = Join-Path $Directory 'd3dcompiler_47.dll'
    if (-not (Test-Path -LiteralPath $Library)) {
        Invoke-WebRequest -Uri $CompilerUrl -OutFile $Library
    }
    $Hash = (Get-FileHash -Algorithm SHA256 -LiteralPath $Library).Hash
    if ($Hash -ne $CompilerHash) {
        Remove-Item -LiteralPath $Library
        throw "d3dcompiler_47.dll has SHA-256 $Hash, not $CompilerHash."
    }
}

function Write-ShaderSource {
    # Writes the file GPUI's build script would have written on Windows.
    [CmdletBinding()]
    param(
        [Parameter(Mandatory)]
        [string]$GpuiDirectory,

        [Parameter(Mandatory)]
        [string]$Directory
    )

    # The list comes from GPUI's own build script, so an update can't leave one out.
    $BuildScript = Get-Content -Raw -LiteralPath (Join-Path $GpuiDirectory 'build.rs')
    if ($BuildScript -notmatch '(?s)let modules = \[(?<List>.*?)\];') {
        throw "GPUI's build script no longer lists its shaders the way this expects."
    }
    $Modules = @([regex]::Matches($Matches.List, '"(\w+)"') | ForEach-Object { $_.Groups[1].Value })
    if ($Modules.Count -eq 0 -or $BuildScript -notmatch '"vs_4_1"' -or $BuildScript -notmatch '"ps_4_1"') {
        throw "GPUI's build script no longer compiles its shaders the way this expects."
    }

    Copy-Item -LiteralPath (Join-Path $GpuiDirectory 'src/shaders.hlsl') -Destination $Directory
    foreach ($Include in Get-ChildItem -LiteralPath (Join-Path $GpuiDirectory 'src') -Filter '*.hlsl') {
        Copy-Item -LiteralPath $Include.FullName -Destination $Directory
    }

    $Saved = @{ WINEPREFIX = $env:WINEPREFIX; WINEDLLOVERRIDES = $env:WINEDLLOVERRIDES; WINEDEBUG = $env:WINEDEBUG }
    Push-Location -LiteralPath $Directory
    try {
        $env:WINEPREFIX = Join-Path $Directory 'wine'
        # Microsoft's library, not Wine's own; and no windows or menu entries.
        $env:WINEDLLOVERRIDES = 'd3dcompiler_47=n;winemenubuilder.exe,mscoree,mshtml='
        $env:WINEDEBUG = '-all'
        $Source = foreach ($Module in $Modules) {
            foreach ($Stage in @(@('vertex', 'vs_4_1'), @('fragment', 'ps_4_1'))) {
                $Entry = "$($Module)_$($Stage[0])"
                $null = Invoke-Native -Program 'wine' -Arguments @(
                    'shaderc.exe', 'shaders.hlsl', $Entry, $Stage[1], "$Entry.bin"
                )
                $Bytes = [System.IO.File]::ReadAllBytes((Join-Path $Directory "$Entry.bin"))
                "const $($Entry.ToUpperInvariant())_BYTES: &[u8] = &[$($Bytes -join ',')];`n"
            }
        }
        [System.IO.File]::WriteAllText((Join-Path $Directory 'shaders_bytes.rs'), -join $Source)
    } finally {
        Pop-Location
        foreach ($Name in $Saved.Keys) {
            Set-Item -LiteralPath "env:$Name" -Value $Saved[$Name]
        }
    }
}

if (-not (Test-Path -LiteralPath (Join-Path $Root 'bundled/native/windows-x86_64/makerom.exe'))) {
    throw 'No staged Windows tools; run tools/stage-bundle.ps1 first.'
}

$Shaders = Join-Path $Work 'shaders'
$Build = Join-Path $Work 'target'
$null = New-Item -ItemType Directory -Force -Path $Shaders, $Build
Invoke-Native -Program 'podman' -Arguments @('build', '--quiet', '--tag', $Image, $Recipe) | Write-Verbose

# Everything is mounted under neutral paths, so no home directory ends up in
# the programs' panic messages.
$Run = @(
    'run', '--rm', '--userns=keep-id', '--security-opt', 'label=disable'
    '--volume', "$($Root):/src:ro"
    '--volume', "$($Build):/target"
    '--volume', "$($Shaders):/shaders"
    '--volume', "$(Join-Path $CargoHome 'registry'):/usr/local/cargo/registry"
    '--volume', "$(Join-Path $CargoHome 'git'):/usr/local/cargo/git"
    '--env', 'CARGO_TARGET_DIR=/target'
    '--env', 'HOME=/tmp'
    '--workdir', '/src'
)

Get-ShaderCompiler -Directory $Shaders
Invoke-Native -Program 'podman' -Arguments ($Run + @(
        $Image, 'x86_64-w64-mingw32-gcc', '-std=c11', '-Wall', '-Wextra', '-Werror', '-O2'
        '-o', '/shaders/shaderc.exe', 'tools/windows-cross/shaderc.c', '-ldxguid'
    ))
Write-ShaderSource -GpuiDirectory (Get-GpuiWindowsDirectory) -Directory $Shaders

if ($SilvestrisMirror) {
    $Run += @(
        '--volume', "$((Resolve-Path -LiteralPath $SilvestrisMirror).ProviderPath):/silvestris.git:ro"
        '--env', 'CARGO_NET_GIT_FETCH_WITH_CLI=true'
        '--env', 'GIT_CONFIG_COUNT=2'
        '--env', 'GIT_CONFIG_KEY_0=url.file:///silvestris.git.insteadOf'
        '--env', 'GIT_CONFIG_VALUE_0=https://github.com/estyseesghosts/silvestris'
        '--env', 'GIT_CONFIG_KEY_1=safe.directory'
        '--env', 'GIT_CONFIG_VALUE_1=*'
    )
}
Invoke-Native -Program 'podman' -Arguments ($Run + @(
        '--env', 'RUSTC_WRAPPER=/src/tools/windows-cross/rustc-wrapper.sh'
        # One file each: MinGW's own libraries ride inside.
        '--env', 'RUSTFLAGS=-C target-feature=+crt-static -C link-arg=-static'
        $Image, 'cargo', 'build', '--release', '--locked', '--target', $Triple
        '-p', 'johjoh-cli', '-p', 'johjoh-gui'
        '--features', 'johjoh-cli/embedded-bundle,johjoh-gui/embedded-bundle'
    )) | Out-Host

Join-Path $Build "$Triple/release"
