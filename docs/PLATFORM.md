# 平台能力矩阵（轻点重写版）

> 状态：开发中（M0–M4）。本文件随实现更新，作为发布前的能力核对表。

## 输入注入

| 平台 / 会话 | 注入方式 | 状态 |
|---|---|---|
| Windows 10/11 | `SendInput`（键盘带扫描码） | ✅ 已实现 |
| Linux X11 | XTest `fake_input` | ✅ 已实现（交叉编译验证） |
| Linux Wayland | `/dev/uinput` 虚拟设备（相对移动） | ✅ 已实现（需 udev 规则/root） |
| Linux Wayland（绝对定位） | libei + RemoteDesktop portal | ⏳ 未实现 |
| Android | AccessibilityService `dispatchGesture` | 🟡 已实现，未编译验证 |

## 屏幕与找图

| 平台 | 截图 | 找色/找图 |
|---|---|---|
| Windows | GDI BitBlt | ✅ 核心算法（金字塔 + 多尺度）已实现 |
| Linux X11 | XGetImage | ✅ 核心算法复用；命令行/服务端接图待接 |
| Linux Wayland | PipeWire portal | ⏳ 未实现 |
| Android | MediaProjection | ⏳ 未实现 |

## 全局热键

| 平台 | 方式 | 状态 |
|---|---|---|
| Windows | `RegisterHotKey` + 消息循环线程 | ✅ |
| Linux X11 | `XGrabKey` + 轮询线程 | ✅ |
| Linux Wayland | GlobalShortcuts portal | ⏳ |
| Android | 无障碍无法全局按键（悬浮窗按钮替代） | 🟡 悬浮窗待做 |

## 录制

| 平台 | 方式 | 状态 |
|---|---|---|
| Windows | 异步按键/光标轮询 + 低级鼠标钩子（滚轮） | ✅ |
| Linux X11 | QueryPointer/QueryKeymap 轮询（无滚轮） | ✅ |
| Android | 无障碍事件 + 悬浮窗（待做） | ⏳ |

## 运行模式与降级

- Linux：X11 优先；Wayland 有 `uinput` 权限时用相对注入；都不可用时进入**只读模式**（可编辑宏、不可注入），不静默失败。
- Android：仅支持无障碍手势范围内的操作；键盘注入不支持（系统限制），依赖按键的脚本会明确报错。
- 所有平台：每项能力（输入/录制/热键/截图）独立探测、独立降级，UI 显示实际后端。

## 数据兼容

- 宏：读取旧版 `Data/*.json`（`Type` 字段、PascalCase），保留热键/循环/点击配置；已用真实数据验证。
- 设置：读取旧版 `settings.json` 全部字段并备份，可一键导入旧宏。
- 脚本：`wait/click/move/key/scroll/log/set/if/while/for/...` 中英双语，语义与旧版一致。
