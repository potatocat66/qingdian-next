# 本地开发工具链（2026-11-28 验证）

## 已安装

| 组件 | 位置 | 说明 |
|---|---|---|
| rustup / cargo / rustc 1.100.1 | `C:\Users\potato_cat\.cargo\bin` | 默认 host 为 MSVC（等待 MSVC 工具链） |
| GNU host 工具链 | `rustup toolchain stable-x86_64-pc-windows-gnu` | 本机无管理员权限时的编译/测试方案 |
| MinGW-w64 (winlibs 16.2.0 UCRT) | `D:\Dev\mingw64\mingw64\bin` | 提供 gcc 作为 GNU 链接器 |

## 免管理员验证命令

```powershell
$env:PATH = 'D:\Dev\mingw64\mingw64\bin;C:\Users\potato_cat\.cargo\bin;' + $env:PATH
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
cd C:\Users\potato_cat\Documents\deepseek-harness\default-workspace\qingdian-next
cargo test --workspace
```

已验证：`cargo check --workspace` 与 `cargo test --workspace` 均通过（2026-11-28）。

## 已知限制

- **MSVC 工具链未安装**：本会话提权被沙箱拒绝（spawn EPERM）。
  - Tauri 2 Windows 发布构建需要 MSVC（`link.exe` + Windows SDK），计划在 CI（GitHub Actions `windows-latest`，自带 MSVC）完成。
  - 本机日常 `cargo check/test` 用 GNU 工具链即可，不受影响。
- 需要写入 PATH 或用 `scripts\dev-env.ps1` 设置环境。
