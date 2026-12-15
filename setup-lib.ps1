# Descarga automatica de libmpv-wrapper.dll y libmpv-2.dll a src-tauri/lib
# Usa el script oficial del plugin (npx tauri-plugin-libmpv-api setup-lib),
# que extrae el .7z de mpv-winbuild con 7z-wasm sin necesitar 7-Zip instalado.
param([switch]$Force)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path

Push-Location $root
try {
    npm run setup:lib
}
finally {
    Pop-Location
}
