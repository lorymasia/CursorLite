# Windows release build. Only the checked executable is copied to dist.
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$root = (Get-Item "$PSScriptRoot\..").FullName
$previousFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location $root
try {
    $target = Join-Path $root 'target\distribution'
    $cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $HOME '.cargo' }
    $rustupHome = if ($env:RUSTUP_HOME) { $env:RUSTUP_HOME } else { Join-Path $HOME '.rustup' }
    $flags = @()
    if ($previousFlags) {
        $flags += $previousFlags
    } elseif ($env:RUSTFLAGS) {
        $flags += $env:RUSTFLAGS.Split(' ', [StringSplitOptions]::RemoveEmptyEntries)
    }

    # rustc applies the last matching prefix. Put nested paths last.
    $paths = [ordered]@{}
    foreach ($path in @($env:USERPROFILE, $HOME, $env:TEMP, $env:TMP, $cargoHome, $rustupHome, $root, $target)) {
        if (!$path) { continue }
        $absolute = [IO.Path]::GetFullPath($path)
        if ($absolute -eq [IO.Path]::GetPathRoot($absolute)) { continue }
        $paths[$absolute.TrimEnd('\','/')] = 'build'
    }
    $paths[$root] = '.'
    foreach ($path in ($paths.Keys | Sort-Object Length)) {
        foreach ($prefix in @($path, $path.Replace('\','/'))) {
            $flags += "--remap-path-prefix=$prefix=$($paths[$path])"
        }
    }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    $options = @('--locked', '--release', '--target-dir', $target)
    cargo test @options
    if ($LASTEXITCODE) { throw 'Release tests failed.' }
    cargo build @options --bin cursorlite
    if ($LASTEXITCODE) { throw 'Release build failed.' }

    $binary = Join-Path $target 'release\cursorlite.exe'
    & "$PSScriptRoot\check-paths.ps1" -File $binary -Prefixes @($paths.Keys)
    $dist = Join-Path $root 'dist'
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $output = Join-Path $dist 'CursorLite.exe'
    Copy-Item -LiteralPath $binary -Destination $output -Force
    $hash = (Get-FileHash -LiteralPath $output -Algorithm SHA256).Hash
    if ($hash -ne (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash) {
        throw 'Release copy failed verification.'
    }
    Write-Host "Verified dist\CursorLite.exe  SHA-256 $hash"
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $previousFlags
    Pop-Location
}
