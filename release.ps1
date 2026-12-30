# Builds dist\Ravelin.exe for a release.
# Rust puts the paths of the source files into the exe, and with them the user name.
# These flags replace them. Cargo's own setting for this, trim-paths, is not stable yet.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }
$cargo = [IO.Path]::GetFullPath($cargo)
$target = [IO.Path]::GetFullPath($target)

$before = $env:CARGO_ENCODED_RUSTFLAGS
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$cargo=cargo"
    "--remap-path-prefix=$PSScriptRoot=ravelin"
    "--remap-path-prefix=$target=target"
) -join [char]0x1f
try {
    cargo build --release --locked
    if ($LASTEXITCODE) { throw 'The build failed' }
}
finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $before
}

$exe = Join-Path $target 'release\ravelin.exe'
$text = [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($exe)).Replace("`0", '')
foreach ($path in $env:USERPROFILE, $cargo, $PSScriptRoot) {
    foreach ($form in $path, $path.Replace('\', '/')) {
        if ($text.IndexOf($form, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            throw "The exe still contains $form"
        }
    }
}
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item $exe dist\Ravelin.exe -Force
"dist\Ravelin.exe  SHA-256 $((Get-FileHash dist\Ravelin.exe -Algorithm SHA256).Hash.ToLower())"
