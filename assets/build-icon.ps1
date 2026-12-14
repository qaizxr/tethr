$ErrorActionPreference = 'Stop'
$manifest = Join-Path $PSScriptRoot '../Cargo.toml'
cargo run --locked --manifest-path $manifest --example build_brand
if ($LASTEXITCODE -ne 0) { throw 'Could not render Tethr brand assets.' }
