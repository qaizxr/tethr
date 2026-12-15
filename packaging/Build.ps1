$ErrorActionPreference = 'Stop'
$oldFlags = $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
    cargo build --locked --release --target x86_64-pc-windows-msvc --bin tethr
    if ($LASTEXITCODE -ne 0) { throw "Tethr build failed" }
    $folder = Join-Path $PWD 'target/distribution'
    if (Test-Path -LiteralPath $folder) { Remove-Item -LiteralPath $folder -Recurse -Force }
    $folder = New-Item -ItemType Directory -Force -Path $folder
    $exe = Copy-Item -LiteralPath 'target/x86_64-pc-windows-msvc/release/tethr.exe' -Destination (Join-Path $folder 'Tethr.exe') -Force -PassThru
    $ofl = Copy-Item -LiteralPath 'assets/inter-OFL.txt' -Destination (Join-Path $folder 'LICENSE-Inter-OFL.txt') -Force -PassThru
    $zip = Join-Path $folder 'Tethr-Windows-x64.zip'
    Compress-Archive -LiteralPath @($exe.FullName, $ofl.FullName) -DestinationPath $zip -Force
    Get-FileHash -Algorithm SHA256 -LiteralPath $exe.FullName, $ofl.FullName, $zip | Format-List
} finally {
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $oldFlags
    Pop-Location
}
