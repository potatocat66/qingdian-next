> **测试版（Beta）v0.1.0**：这是大版本重写后的首个公开测试版，功能已可日常使用，但仍有已知限制（见文档）。旧版 v1.3.0 继续保留、不受影响。
> 下载：见 [Releases](../../releases) · 问题反馈：请开 Issue 并附截图与复现步骤。
# 轻点 Next（跨平台重写，开发中，未发布）

> 目标：Rust 核心 + Tauri 2，摆脱 WinUI/Windows App SDK。
> 平台：Windows 完整、Linux 多后端（X11 / libei / uinput）、Android 无障碍服务。
> iOS 不做（系统不允许全局输入注入）。
> **在用户明确同意前不发布任何 Release。**

## 仓库结构

```
crates/core/      跨平台核心：动作模型、脚本引擎、宏、配置
crates/platform/  平台抽象 trait 与能力探测（不含具体实现）
apps/desktop/     Tauri 2 桌面壳（Windows/Linux）+ 将来的 Android 工程
docs/             架构与迁移说明
```

## 平台能力矩阵

| 能力 | Windows | Linux X11 | Linux Wayland (libei) | Linux uinput | Android |
|---|---|---|---|---|---|
| 注入点击/按键 | SendInput | XTest | EIS | /dev/uinput | AccessibilityService |
| 录制 | 低级钩子 | XRecord | 合成器支持决定 | evdev 读取 | 无障碍事件 |
| 全局热键 | WH_KEYBOARD_LL | XGrabKey | GlobalShortcuts portal | 无 | 悬浮球/通知 |
| 找图 | GDI | XGetImage | PipeWire portal | grim/portal | MediaProjection |
| 降级行为 | — | — | 无 portal→uinput→只读 | 无权限→只读 | 未授权→提示开启 |

运行时按 `XDG_SESSION_TYPE` + 可用能力逐项探测：**每项能力独立降级，不静默失败**。

## 当前状态

- M0 骨架完成：`cargo check --workspace` / `cargo test --workspace` 通过（GNU 工具链验证）
- M1 文字脚本 DSL 已移植：中英文关键字、行号报错、块嵌套校验、export 往返（含 findcolor/findimage）
- M3 宏列表与设置已接入界面：读取 Data/*.json、运行宏、设置自动保存（settings.json）
- M3 宏存储：读写旧版 qingdian `Data/*.json`（Type/PascalCase 兼容、8MB 上限、损坏跳过），3 项测试
- M3 CI：Windows(MSVC) 测试+Release 构建，Linux 编译检查（Tauri 依赖）
- M3 连点引擎 + Tauri 命令 + 前端界面：5 种点击模式、抖动、上限、F8/F12 热键、脚本运行（3 项引擎测试）
- M2 Tauri 2 壳已可编译：`cargo check/build -p qingdian-desktop` 在本机 GNU 工具链通过（19s 检查 / 146s 构建）；沙箱内 GUI 启动验证受限，改由 CI 验证
- M2 Windows 全局热键完成：独立消息循环线程 + RegisterHotKey，事件通过 channel 提供（2 项测试，1 项真实注册手动测试）
- M2 Windows 宏运行器完成：解释器接入 SendInput/截屏/找色/找图，`run_script()` 可执行完整脚本（8 项测试，1 项真实输入手动测试）
- M2 找图算法移植完成：8 倍金字塔粗筛 + ±16px 局部精修 + 多尺度 1.0/0.95/1.05（5 项测试）
- M2 Windows 平台层完成：SendInput 注入（扫描码）、光标/屏幕、GDI 截图、找色算法（4 项测试）
- M1 脚本引擎已移植：表达式解析/求值、if/elif/else、while/for/loop、break/continue、内置函数；**23 项 Rust 单测通过、0 警告**
- 工具链说明见 `docs/TOOLCHAIN.md`；本地环境脚本 `scripts/dev-env.ps1`
- MSVC 工具链待安装（提权被环境拦截），Windows Tauri 发布构建计划放到 CI

## 路线图

- M0 骨架与核心模型（进行中）
- M1 Windows 最小可用：连点 / 热键 / 托盘 / 脚本
- M2 Linux X11 完整；Wayland(libei/uinput) 尽力；AppImage + deb
- M3 Android 无障碍服务，侧载 APK
- M4 旧版数据迁移（qingdian v1.3.0 的宏/设置 JSON 兼容）

## 不发布策略

旧版 qingdian（WinUI）继续作为已发布版本存在；
新版完成并经用户确认前，不创建 tag、不创建 Release、不推送发布说明。




































