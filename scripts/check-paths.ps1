[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$File,
    [string[]]$Prefixes = @()
)

$ErrorActionPreference = 'Stop'
$bytes = [IO.File]::ReadAllBytes((Get-Item -LiteralPath $File).FullName)
if ($bytes.Length -lt 2) { throw 'Empty or incomplete executable.' }

# A wide string can start at either byte alignment in a PE file.
$texts = @(
    [Text.Encoding]::UTF8.GetString($bytes)
    [Text.Encoding]::Unicode.GetString($bytes)
    [Text.Encoding]::Unicode.GetString($bytes, 1, $bytes.Length - 1)
)
$paths = $Prefixes + @($env:USERPROFILE, $HOME, $env:CARGO_HOME, $env:RUSTUP_HOME)
foreach ($text in $texts) {
    $normalized = $text.Replace('\','/')
    if ($normalized -match '(?i)/(?:users|home)/[^/\x00]+/') {
        throw 'Release blocked: a user directory was found.'
    }
    foreach ($path in $paths) {
        if (!$path -or $path -eq [IO.Path]::GetPathRoot($path)) { continue }
        if ($normalized.IndexOf($path.Replace('\','/'), [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            throw 'Release blocked: a local build path was found.'
        }
    }
    foreach ($name in @($env:USERNAME, $env:COMPUTERNAME)) {
        if ($name -and $name.Length -ge 5 -and $normalized -match ('(?i)(?<![\w-])' + [regex]::Escape($name) + '(?![\w-])')) {
            throw 'Release blocked: a local account or computer name was found.'
        }
    }
}
