# 更新日志（重写版）

## 0.1.0（未发布，开发中）

> 重写自旧版「轻点」（WinUI 3 + .NET），改为 Rust 核心 + Tauri 2。
> 旧仓库与 v1.3.0 发布保持不动；本版本在用户明确批准前**不发布**。

### 新增 · 核心

- 平台无关核心 crate：动作模型、宏/设置数据模型（兼容旧版 JSON）
- 文字脚本 DSL：中英双语关键字、行号报错、块结构校验、导出往返
- 表达式引擎 + 内置函数（random/round/abs 等）+ 控制流解释器（if/elif/else、while、for、loop、break/continue、变量）
- 找图算法：8 倍金字塔粗筛 + ±16px 精修 + 多尺度 1.0/0.95/1.05；找色（容差）
- 旧版数据读取：宏（`Type` 字段/PascalCase/热键/循环/点击配置）、设置（40 字段全量）
- 真实旧版数据验证工具：`cargo run -p qingdian-core --example legacy_check -- <目录>`

### 新增 · Windows

- SendInput 注入（键盘带扫描码）、光标/屏幕、GDI 截图
- 全局热键（RegisterHotKey 消息循环线程，可配置 F8/F9/F12）
- 托盘图标：显示/开始停止/退出；关闭到托盘；单实例
- 连点引擎：5 种模式（单点/双击/长按/左右交替/连发）、间隔/限次/抖动、固定坐标或跟随光标、音效反馈
- 宏运行器：把脚本解释器接到真实输入/截屏（点击/等待/按键/滚轮/找色/找图）
- 录制：按键/光标轮询 + 低级鼠标钩子（滚轮），停止自动保存宏；可设置录制后自动回放
- 运行行为：启动倒计时、开始连点时隐藏窗口
- 设置持久化：窗口位置/尺寸/主题/置顶/声音/热键/位置模式等
- 界面：连点面板、宏列表/运行、宏编辑（增删/排序/保存）、脚本校验/导出/另存、录制面板、旧版迁移

### 新增 · Linux

- 会话探测：Windows / X11 / Wayland / Android
- X11 后端：XTest 注入、XGetImage 截图、XGrabKey 全局热键、QueryPointer/QueryKeymap 录制
- Wayland 后端：`/dev/uinput` 虚拟设备（相对移动、鼠标键、滚轮、组合键）
- portal 能力探测：D-Bus 会话、GlobalShortcuts / Screenshot 提示与降级
- 打包：deb / AppImage 配置与构建脚本；跨平台 CI 工作流

### 新增 · Android

- 无障碍服务：dispatchGesture 点击/长按/滑动、连点循环
- 悬浮窗坐标拾取（可拖动准星，保存点击点）
- MediaProjection 截屏找色（授权后输入颜色设置点击点）
- JNI 桥接设计文档（找图/脚本复用 Rust 核心）

### 工程

- 一键验证脚本 `scripts/verify.ps1`（测试 / Linux 交叉编译 / 旧版数据 / 桌面构建）
- CI：Windows（测试+构建+NSIS）、Linux（测试+deb/AppImage）、Android（assembleDebug）
- 文档：平台能力矩阵、JNI 设计、发布检查清单、状态总览

### 已知限制（发布说明需列出）

- Wayland 绝对定位（libei）与 portal 热键/截图尚未接入
- Android 找图 JNI 与脚本运行未完成（仅找色 Kotlin 实现）
- Linux 录制不含滚轮（X11 轮询限制）
- Windows 发布构建需 MSVC（CI），GNU 工具链仅本地开发
- GUI 需真实桌面环境验证（本开发会话沙箱无法显示窗口）
