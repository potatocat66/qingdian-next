# 发布前检查清单（轻点重写版）

> 本清单用于「用户明确同意发布」之后的发布流程；在此之前不创建任何 Release/tag/推送。

## 1. 不发布条款

- [ ] 已获得用户明确批准（当前：**未批准，禁止发布**）
- [ ] 旧仓库 `potatocat66/qingdian` 与 v1.3.0 发布保持原样（不改动、不覆盖）
- [ ] 新项目仓库地址/命名、许可证、README 已与用户确认

## 2. 构建矩阵

| 目标 | 命令 | 产物 |
|---|---|---|
| Windows | `pwsh scripts/build-windows.ps1`（CI: windows-latest） | `target/release/qingdian-desktop.exe` + NSIS 安装包 |
| Linux | `bash scripts/build-linux.sh`（CI: ubuntu-latest） | `.deb` + `.AppImage` |
| Android | `cd android && gradle assembleDebug`（CI 已配置） | `app-debug.apk` |

## 3. 本地验证（每次发布前）

```powershell
# Windows：核心 + 平台测试
scripts\dev-env.ps1   # 设置 GNU 工具链环境
cargo test --workspace          # 期望：core 34 + platform 20 通过，2 项手动忽略

# 真实宏/设置兼容性
cargo run -p qingdian-core --example legacy_check -- D:\Apps\winui-clicker\Data
# 期望：宏数量、设置（主题/窗口/热键）解析成功，读取错误 0

# Linux 代码编译检查（Windows 主机交叉）
cargo check -p qingdian-platform --target x86_64-unknown-linux-gnu

# 桌面端构建
cargo build -p qingdian-desktop
```

## 4. 功能核对（Windows）

- [ ] 连点：5 种模式、间隔、限次、抖动；F8 开始/停止；F12 停止
- [ ] 热键：F8/F9/F12 全局生效（窗口失焦）
- [ ] 托盘：显示/开始停止/退出；关闭窗口到托盘
- [ ] 宏：列表读取（旧版格式）、运行、编辑（增删/排序/保存）
- [ ] 脚本：校验、运行、从宏导出、另存为宏
- [ ] 录制：点击/按键/滚动/移动；停止后保存宏
- [ ] 找色/找图：脚本 `findcolor`/`findimage` 执行成功
- [ ] 设置：窗口位置/尺寸/主题/置顶/声音持久化
- [ ] 迁移：旧版 `Data` 目录导入设置 + 宏

## 5. 功能核对（Linux，需 CI 或真机）

- [ ] X11：注入点击/按键有效、截图找色有效、XGrabKey 热键触发
- [ ] Wayland：`/dev/uinput` 可用时相对注入；不可用时只读降级提示
- [ ] deb/AppImage 可安装/启动，图标与桌面项正确

## 6. 功能核对（Android，需真机）

- [ ] 无障碍服务授权后可连点（坐标经悬浮窗或找色设置）
- [ ] MediaProjection 授权后找色命中并设为点击点
- [ ] 前台通知正常、退出服务后释放资源

## 7. 已知限制（发布说明需写清）

- Wayland 绝对定位与 portal 截图/热键未实现（libei/PipeWire 后续）
- Android 无法全局注入按键（系统限制）；找图/JNI 桥未完成
- Linux 录制不含滚轮（X11 轮询限制）
- Windows 需 MSVC 构建工具链；GNU 工具链仅供本地开发（链接器 manifest 警告）
- 沙箱内无法验证 GUI 窗口，需真实桌面环境冒烟

## 8. 发布动作（批准后执行）

1. `cargo test --workspace` + 平台构建全绿
2. 打 tag（semver）、写 CHANGELOG、生成安装包校验 SHA256
3. 创建 Release（仅新仓库；旧仓库保持 v1.3.0 不动）
4. 更新 README 下载链接与迁移说明
