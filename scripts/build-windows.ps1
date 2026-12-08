$ErrorActionPreference = 'Stop'
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$cargoDir = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
$flags = @(
    "--remap-path-prefix=$root=/switcher",
    "--remap-path-prefix=$cargoDir=/cargo",
    "--remap-path-prefix=$env:USERPROFILE=/profile",
    '-C', 'link-arg=/PDBALTPATH:%_PDB%'
)

Push-Location (Join-Path $root 'windows-rust')
try {
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
    cargo build --release --locked
    if ($LASTEXITCODE) { exit $LASTEXITCODE }
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    Pop-Location
}
