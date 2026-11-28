# 轻点 Windows 打包（需要 MSVC 工具链 + tauri-cli）
# 用法：pwsh scripts/build-windows.ps1 [-Debug]
param([switch]$Debug)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    if (-not (Get-Command cargo-tauri -ErrorAction SilentlyContinue)) {
        cargo install tauri-cli --locked
    }
    if ($Debug) {
        cargo tauri build --debug
    } else {
        cargo tauri build
    }
    Write-Host '产物：apps/desktop/target/release/bundle/'
} finally {
    Pop-Location
}
