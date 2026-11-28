# 轻点 Android（开发中）

Android 端通过 **AccessibilityService（无障碍服务）** 实现点击/长按/滑动，不依赖 root，
也不依赖 Windows 的注入方式；这是 Android 平台唯一合规的全局手势自动化方案。

## 当前能力

- 无障碍服务已声明并配置 `canPerformGestures`
- 连点循环（间隔可调，默认点屏幕中心）
- 单击 / 长按 / 滑动 API 已实现，供后续悬浮窗与脚本调用
- MediaProjection 截屏找色（授权后可在主界面输入颜色并设为点击点）
- 悬浮窗坐标拾取（`TYPE_APPLICATION_OVERLAY`，可拖动准星，「设为点击点」保存到 SharedPreferences）
- 主界面：跳转无障碍设置、悬浮窗权限申请、坐标显示、间隔输入、开始/停止、状态显示

## 尚未实现（后续轮次）

| 能力 | 方案 |
|---|---|
| 坐标拾取 | ✅ 悬浮窗准星已实现（`OverlayService`） |
| 找色 | ✅ `MediaProjection` 截屏 + Kotlin 扫描（`ScreenCaptureService`） |
| 找图 | `MediaProjection` 帧 → JNI 复用 Rust 核心（设计见 `docs/ANDROID-JNI.md`） |
| 脚本/宏 | Rust 核心解释器通过 JNI 调 Kotlin 手势 API |
| 全局按键 | Android 无障碍无法注入任意按键；可做返回/主页/最近任务等 `performGlobalAction`，其余需 root（默认降级提示） |
| 录制 | 无障碍事件有限，需悬浮窗 + 自绘控制条实现（后续） |

## 构建

需要 Android Studio（或 SDK + JDK17）：

1. 用 Android Studio 打开本目录（`android/`）
2. 首次同步会自动下载 Gradle/AGP 依赖
3. 运行到设备或生成 APK：`./gradlew assembleDebug`
4. 安装后在系统「无障碍」设置里开启「轻点」服务

```bash
# 命令行构建（需自行配置 ANDROID_HOME 与 JDK17）
./gradlew assembleDebug
# 产物：app/build/outputs/apk/debug/app-debug.apk
```

## 说明

- 本工程是重写版的一部分，与 Windows/Linux 共用 `crates/core` 的宏格式与脚本语义；
  Rust↔Kotlin 的 JNI 桥在接入 `MediaProjection`/找图时加入。
- 不采集、不上传任何数据；操作日志只留在本机。


