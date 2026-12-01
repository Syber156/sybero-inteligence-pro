# Sybero Inteligence Pro — build Windows reproduzível (Release, portátil e instalador).
# Desenvolvido por Marcelo de Oliveira Lima
# Requisitos: Rust (x86_64-pc-windows-msvc), Flutter, Visual Studio Build Tools (C++), Inno Setup 6 (iscc no PATH).
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
cargo build -p sybero-ffi --release
New-Item -ItemType Directory -Force apps/desktop/native/windows | Out-Null
Copy-Item target/release/sybero_native.dll apps/desktop/native/windows/ -Force
Push-Location apps/desktop
flutter pub get
flutter build windows --release
$rel = "build/windows/x64/runner/Release"
if (-not (Test-Path "$rel/SyberoInteligencePro.exe")) { throw "Executável não gerado" }
if (-not (Test-Path "$rel/sybero_native.dll")) { Copy-Item ../../target/release/sybero_native.dll $rel -Force }
New-Item -ItemType Directory -Force ../../dist | Out-Null
Compress-Archive -Path "$rel/*" -DestinationPath ../../dist/SyberoInteligencePro-portable-win64.zip -Force
iscc installer/SyberoInteligencePro.iss
Pop-Location
Pop-Location
Write-Host "Artefatos em dist/"
