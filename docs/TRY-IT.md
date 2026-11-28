# 轻点重写版 · 试用指南

> 本指南用于你在自己的 Windows 桌面上实际试用新版本。
> 开发会话沙箱无法显示 GUI 窗口，因此界面相关验证需要你完成。

## 1. 运行位置

```
C:\Users\potato_cat\Documents\deepseek-harness\default-workspace\qingdian-next\target\debug\qingdian-desktop.exe
```

> 如果还没构建或想重新构建：
> ```powershell
> cd C:\Users\potato_cat\Documents\deepseek-harness\default-workspace\qingdian-next
> pwsh scripts\dev-env.ps1
> cargo build -p qingdian-desktop
> ```

## 2. 数据位置

- 配置：`<exe 同目录>\Data\settings.json`（首次运行自动创建）
- 宏：`<exe 同目录>\Data\*.json`（旧版格式，可直接导入）
- 录制产物：同目录 `Data\录制_<时间戳>.json`
- 迁移备份：`Data\legacy_settings.json`

## 3. 建议验证顺序（约 5 分钟）

1. **打开窗口**：标题「轻点」，左侧/上方为连点面板
2. **从旧版迁移**：点「导入设置与宏」，路径默认 `D:\Apps\winui-clicker\Data`，查看输出（迁移宏数、热键、备份路径）
3. **连点**：点「拾取当前位置」选一个安全位置 → 间隔 200ms、限次 5 → 开始（F8）→ 观察计数与停止（F12）
4. **宏**：宏列表选中旧宏 → 运行宏 → 看输出；再用「载入选中宏」→ 编辑器增删动作 → 保存
5. **脚本**：脚本框里写 `wait 0.5` + `click` → 校验语法 → 运行脚本
6. **录制**：F9 开始录制 → 点几下/滚轮 → F9 停止 → 宏列表出现「录制_xxx」
7. **托盘**：最小化后从托盘图标恢复；关闭窗口应隐藏到托盘；托盘「退出」真正退出
8. **设置**：切换深/浅主题、置顶、启动倒计时，重启后应保留

## 4. 常见问题

| 现象 | 说明 |
|---|---|
| 首次启动被 SmartScreen 拦截 | 未签名程序，选「更多信息 → 仍要运行」 |
| F8/F9 无反应 | 热键可能被其它程序占用；可在 `Data\settings.json` 改 `HotkeyClick/HotkeyMacro/HotkeyEmergency`（VK 数字）后重启 |
| 连点没反应 | 目标程序可能以管理员运行；以管理员身份运行轻点 |
| 找图失败 | 检查模板图片路径（相对 exe 或 `Data/screenshots`）；可调低阈值 |
| 旧宏导入后动作不对 | 把旧宏文件发我，我按真实数据修复兼容 |
| Ctrl+C 关闭 | 托盘「退出」才是正常退出（关闭按钮只隐藏） |

## 5. 如何反馈

把以下内容告诉我即可：
- 现象（截图最好）
- 是否在 `Data\` 下产生错误日志/异常文件
- 复现步骤（哪个按钮、什么参数）

## 6. 安全与数据

- 不发任何网络请求、不上传数据
- 旧版程序与数据目录完全未改动；迁移只是复制
- 连点/录制只对本机生效，停止时自动释放鼠标

## 7. 发布状态

**新版本尚未发布任何 Release**；旧仓库 `potatocat66/qingdian` 与 v1.3.0 保持原样。
等你验证认可并明确说「可以发布」后才会进入发布流程（见 `docs/RELEASE-CHECKLIST.md`）。
