# 本地开发环境（GNU 工具链，免管理员）
$env:PATH = 'D:\Dev\mingw64\mingw64\bin;C:\Users\potato_cat\.cargo\bin;' + $env:PATH
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
$env:HTTP_PROXY = 'http://127.0.0.1:4780'
$env:HTTPS_PROXY = 'http://127.0.0.1:4780'
$env:NO_PROXY = '127.0.0.1,localhost'
Write-Host 'Rust env ready (gnu toolchain + mingw)' -ForegroundColor Green
