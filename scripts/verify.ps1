# 轻点重写版 · 一键验证脚本（仅本地开发使用；不发布任何内容）
# 用法：pwsh scripts/verify.ps1 [-SkipBuild]
param([switch]$SkipBuild)

$ErrorActionPreference = 'Continue'
$root = Join-Path $PSScriptRoot '..'
Push-Location $root
$results = New-Object System.Collections.Generic.List[object]

function Add-Result([string]$name, [bool]$ok, [string]$detail) {
    $results.Add([pscustomobject]@{ Name = $name; Ok = $ok; Detail = $detail })
    $tag = if ($ok) { 'PASS' } else { 'FAIL' }
    Write-Host ("[{0}] {1} {2}" -f $tag, $name, $detail)
}

try {
    # 环境：GNU 工具链 + MinGW + 代理
    $env:PATH = 'D:\Dev\mingw64\mingw64\bin;C:\Users\potato_cat\.cargo\bin;' + $env:PATH
    $env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
    $env:HTTP_PROXY = 'http://127.0.0.1:4780'
    $env:HTTPS_PROXY = 'http://127.0.0.1:4780'
    $env:NO_PROXY = '127.0.0.1,localhost'

    # 1) 全工作区测试
    $log = Join-Path $root 'verify-tests.log'
    $err = Join-Path $root 'verify-tests.err'
    $process = Start-Process 'C:\Users\potato_cat\.cargo\bin\cargo.exe' -ArgumentList @('test', '--workspace') `
        -NoNewWindow -Wait -PassThru -RedirectStandardOutput $log -RedirectStandardError $err
    $summary = (Get-Content $log -ErrorAction SilentlyContinue | Select-String 'test result: ok\.')
    Add-Result 'cargo test --workspace' ($process.ExitCode -eq 0) (($summary | ForEach-Object { $_.Line.Trim() }) -join ' | ')

    # 2) Linux 交叉编译检查
    $log2 = Join-Path $root 'verify-linux.log'
    $err2 = Join-Path $root 'verify-linux.err'
    $process2 = Start-Process 'C:\Users\potato_cat\.cargo\bin\cargo.exe' `
        -ArgumentList @('check', '-p', 'qingdian-platform', '--target', 'x86_64-unknown-linux-gnu') `
        -NoNewWindow -Wait -PassThru -RedirectStandardOutput $log2 -RedirectStandardError $err2
    Add-Result 'Linux 交叉编译检查' ($process2.ExitCode -eq 0) 'x86_64-unknown-linux-gnu'

    # 3) 旧版真实数据兼容性（存在才跑）
    $legacy = 'D:\Apps\winui-clicker\Data'
    if (Test-Path $legacy) {
        $log3 = Join-Path $root 'verify-legacy.log'
        $err3 = Join-Path $root 'verify-legacy.err'
        $process3 = Start-Process 'C:\Users\potato_cat\.cargo\bin\cargo.exe' `
            -ArgumentList @('run', '-q', '-p', 'qingdian-core', '--example', 'legacy_check', '--', $legacy) `
            -NoNewWindow -Wait -PassThru -RedirectStandardOutput $log3 -RedirectStandardError $err3
        $content = Get-Content $log3 -ErrorAction SilentlyContinue -Encoding UTF8
        $macroCount = ($content | Select-String '宏数量').Line
        Add-Result '旧版数据兼容性' ($process3.ExitCode -eq 0) "$macroCount"
    } else {
        Add-Result '旧版数据兼容性' $false '未找到 D:\Apps\winui-clicker\Data'
    }

    # 4) 桌面端构建
    if (-not $SkipBuild) {
        $log4 = Join-Path $root 'verify-build.log'
        $err4 = Join-Path $root 'verify-build.err'
        $process4 = Start-Process 'C:\Users\potato_cat\.cargo\bin\cargo.exe' `
            -ArgumentList @('build', '-p', 'qingdian-desktop') `
            -NoNewWindow -Wait -PassThru -RedirectStandardOutput $log4 -RedirectStandardError $err4
        $exe = Get-Item (Join-Path $root 'target\debug\qingdian-desktop.exe') -ErrorAction SilentlyContinue
        $detail = if ($exe) { "exe {0:N1} MB" -f ($exe.Length / 1MB) } else { 'exe 缺失' }
        Add-Result '桌面端构建' ($process4.ExitCode -eq 0) $detail
    }
    # 5) CLI 构建与旧版数据检查
    $log5 = Join-Path $root 'verify-cli.log'
    $err5 = Join-Path $root 'verify-cli.err'
    $process5 = Start-Process 'C:\Users\potato_cat\.cargo\bin\cargo.exe' `
        -ArgumentList @('build', '-q', '-p', 'qingdian-cli') `
        -NoNewWindow -Wait -PassThru -RedirectStandardOutput $log5 -RedirectStandardError $err5
    if ($process5.ExitCode -eq 0 -and (Test-Path 'D:\Apps\winui-clicker\Data')) {
        $cli = Join-Path $root 'target\debug\qingdian-cli.exe'
        $cliOut = & $cli legacy 'D:\Apps\winui-clicker\Data' 2>&1
        $cliExit = $LASTEXITCODE
        Add-Result 'CLI 旧版数据检查' ($cliExit -eq 0) (($cliOut | Select-Object -First 1) -join '')
    } else {
        Add-Result 'CLI 旧版数据检查' $false 'CLI 构建失败或旧版目录不存在'
    }
}
finally {
    Pop-Location
    Get-ChildItem $root -Filter 'verify-*' | Remove-Item -Force -ErrorAction SilentlyContinue
}

$failed = @($results | Where-Object { -not $_.Ok })
Write-Host ''
Write-Host ("验证结果：{0}/{1} 通过" -f ($results.Count - $failed.Count), $results.Count)
if ($failed.Count -gt 0) {
    Write-Host '失败项：'
    $failed | ForEach-Object { Write-Host ("  - {0}：{1}" -f $_.Name, $_.Detail) }
    exit 1
}
exit 0
