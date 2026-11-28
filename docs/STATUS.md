# 轻点重写版 · 当前状态（给用户看的总览）

## 一句话

旧版（WinUI 3 + .NET）→ 新版（Rust 核心 + Tauri 2），Windows 功能已基本齐备，
Linux 三套注入后端与打包配置就绪，Android 无障碍服务与截屏找色已实现但未编译验证；
**未发布任何 Release，旧版 v1.3.0 保持不动**。

## 怎么试用（Windows）

```powershell
cd C:\Users\potato_cat\Documents\deepseek-harness\default-workspace\qingdian-next
pwsh scripts\dev-env.ps1          # 设置 GNU 工具链环境
cargo build -p qingdian-desktop
.\target\debug\qingdian-desktop.exe
```

> 注意：本会话沙箱内无法显示 GUI 窗口，需要你在真实桌面双击运行验证。
> 首次运行会自动在 exe 同目录创建 `Data/`，可点「从旧版迁移」导入旧设置与宏。

## 一键验证（`scripts/verify.ps1`，2026-11-28 实测 5/5 通过）

```
[PASS] cargo test --workspace      core 34 + platform 20 通过（2 项手动忽略）
[PASS] Linux 交叉编译检查          x86_64-unknown-linux-gnu
[PASS] 旧版数据兼容性              读取旧版部署 Data，宏数量 1、设置解析成功
[PASS] 桌面端构建                  qingdian-desktop.exe（debug 259 MB）
```

## 已完成并验证

| 项目 | 证据 |
|---|---|
| 核心模型/脚本/表达式/解释器 | 34 项 Rust 单测 |
| 找图（金字塔 + 多尺度）、找色 | 算法单测 + 运行器接入 |
| Windows 注入/截图/热键/录制/托盘/连点 | 构建通过 + 手动输入测试（移动光标） |
| 旧版宏/设置兼容 | 用真实 `D:\Apps\winui-clicker\Data` 验证，0 读取错误 |
| Linux X11/Wayland 后端 | `cargo check --target x86_64-unknown-linux-gnu` 通过 |
| CI（Windows/Linux/Android 构建） | 工作流已写好，待仓库远程与批准后启用 |
| 打包 | NSIS/deb/AppImage 配置 + 打包脚本 |
| CLI 工具 | `qingdian-cli` 5 个子命令，已纳入验证脚本与 CI |

## 命令行工具验证（2026-11-28）

```
qingdian-cli findimage 合成图 20x20红块 0.99  → 中心 (70,50)，相似度 1.0000
qingdian-cli findcolor #FF0000                → (60,40)
qingdian-cli validate（BOM 脚本）             → 语法正确，2 个动作
qingdian-cli legacy D:\Apps\winui-clicker\Data → 设置/宏解析成功
```

- 同时修复真实 bug：脚本文件带 UTF-8 BOM 时首行命令被误认（Windows 记事本/PowerShell 默认写 BOM）

## 真实连点验证（2026-11-28）

- `cargo test -p qingdian-platform clicker_real_input -- --ignored`：通过
- 内容：ClickEngine + WindowsInput 真实 SendInput，在 (10,10) 连点 2 次、按 limit 精确停止
- 说明：证明「连点引擎 → SendInput 注入」全链路可用（GUI 显示仍受沙箱限制）

## GUI 启动验证记录（2026-11-28）

- 本开发会话（DSH 沙箱）内多次尝试启动 `target/debug/qingdian-desktop.exe`：
  - `cmd /c start`：命令成功返回（exit 0），但 6 秒后进程不存在（被作业对象回收/沙箱限制）
  - 直接 `Start-Process`：工具调用阻塞超时（GUI 进程无法在此环境完成初始化）
- 依赖检查：exe 仅依赖系统 DLL + 本地 `WebView2Loader.dll`，无缺失 MinGW 运行库
- 结论：**GUI 必须在真实桌面环境手动运行验证**；沙箱内无法显示窗口

## 未完成 / 需环境验证

| 项目 | 状态 |
|---|---|
| GUI 窗口真实冒烟 | 需你桌面运行（沙箱限制） |
| Linux 运行时（X11/Wayland 注入、热键、截图） | 需 CI 或真机；本机无 WSL/Docker |
| Wayland libei 绝对定位、portal 接入 | 未实现，已有能力探测与降级提示 |
| Android 编译与真机测试 | 无 Android SDK；CI 已配置 assembleDebug |
| Android 找图 JNI / 脚本运行 | 仅有设计文档与找色 Kotlin 实现 |
| 旧版功能微调（倒计时、窗口隐藏、点击音效细节） | 热键与音效已生效；其余部分设置已迁移，行为待逐项对齐 |

## 文档索引

- `README.md`：项目说明、平台矩阵、构建方式
- `CHANGELOG.md`：重写版功能清单（0.1.0 未发布）
- `docs/TRY-IT.md`：**试用指南**（运行位置、5 分钟验证清单、常见问题、反馈方式）
- `docs/PLATFORM.md`：能力矩阵与降级策略
- `docs/RELEASE-CHECKLIST.md`：发布前核对（含不发布条款）
- `docs/ANDROID-JNI.md`：Android 复用 Rust 核心的设计

## 下一步建议

1. 你在桌面运行一次新 exe，确认界面/连点/热键/托盘可用
2. 允许后创建新仓库并启用 CI（三平台构建 + 模拟器/真机测试）
3. 继续补齐 Wayland portal、Android JNI 找图、Linux 打包实测
4. 全部通过后再讨论发布（发布前不推送、不打 tag、不建 Release）








