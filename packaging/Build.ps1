$ErrorActionPreference = 'Stop'
$oldFlags = $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
    cargo build --locked --release --target x86_64-pc-windows-msvc --bin tethr
    if ($LASTEXITCODE -ne 0) { throw "Tethr build failed" }
    $folder = New-Item -ItemType Directory -Force -Path 'target/distribution'
    $files = @(
        (Copy-Item -LiteralPath 'target/x86_64-pc-windows-msvc/release/tethr.exe' -Destination (Join-Path $folder 'Tethr.exe') -Force -PassThru)
        (Copy-Item -LiteralPath 'packaging/Install.cmd' -Destination $folder -Force -PassThru)
        (Copy-Item -LiteralPath 'README.md' -Destination $folder -Force -PassThru)
        (Copy-Item -LiteralPath 'DESIGN.md' -Destination $folder -Force -PassThru)
    )
    $files += Get-Item assets/OFL.txt, assets/inter-OFL.txt | Copy-Item -Destination $folder -Force -PassThru
    $zip = Join-Path $folder 'Tethr-Windows-x64.zip'
    Compress-Archive -LiteralPath $files.FullName -DestinationPath $zip -Force
    Get-FileHash -Algorithm SHA256 -LiteralPath $files[0].FullName, $zip | Format-List
} finally {
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = $oldFlags
    Pop-Location
}

