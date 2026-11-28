# Android JNI 桥接设计（找图/脚本复用 Rust 核心）

状态：**设计稿**。当前 Android 端找色用 Kotlin 实现（`ScreenCaptureService.findColor`），
找图与脚本解释器计划通过 JNI 复用 `crates/core`，避免两份实现漂移。

## 目标

- Android 复用 Rust 的找图算法（金字塔 + 多尺度）、脚本解析/解释器、宏数据模型
- Kotlin 负责：权限、MediaProjection 帧、无障碍手势、悬浮窗
- 边界清晰：Rust 纯计算，Kotlin 负责 Android API

## 构建方式

1. `crates/android` 新增 `cdylib` crate（`crate-type = ["cdylib"]`）
2. 用 `cargo-ndk` 交叉编译到 `arm64-v8a` / `armeabi-v7a` / `x86_64`：
   ```bash
   cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 build --release -p qingdian-android
   ```
3. 产物 `.so` 复制到 `android/app/src/main/jniLibs/<abi>/libqingdian.so`
4. Kotlin 侧 `System.loadLibrary("qingdian")`

## 接口草案

```kotlin
object NativeCore {
    init { System.loadLibrary("qingdian") }

    /** 找色：返回 [x, y] 或空数组（帧为 RGBA8888，行优先）。 */
    external fun findColor(
        pixels: ByteArray, width: Int, height: Int,
        r: Int, g: Int, b: Int, tolerance: Int
    ): IntArray

    /** 找图：模板为 RGBA8888，返回 [x, y]（中心坐标）或空数组。 */
    external fun findImage(
        screen: ByteArray, screenWidth: Int, screenHeight: Int,
        template: ByteArray, templateWidth: Int, templateHeight: Int,
        threshold: Float
    ): FloatArray

    /** 解析脚本并返回错误行号（空数组 = 通过）。 */
    external fun validateScript(text: String): IntArray
}
```

对应 Rust 导出（`crates/android/src/lib.rs`）：

```rust
#[no_mangle]
pub extern "system" fn Java_com_potatocat_qingdian_NativeCore_findColor(
    env: JNIEnv, _class: JClass, pixels: JByteArray,
    width: jint, height: jint, r: jint, g: jint, b: jint, tolerance: jint,
) -> jintArray
```

内部直接调用 `qingdian_core::image::find_image` / 现有找色逻辑。

## 线程与生命周期

- 空闲查询帧：`ImageReader` 回调 → 复制最近一帧到缓冲；JNI 调用在后台线程
- 大数组传输用 `JNIEnv::byte_array` 的 `GetByteArrayElements`（避免逐像素 JNI 往返）
- 找不到时返回长度为 0 的数组，Kotlin 侧判空

## 尚未决策

- MediaProjection 帧的像素格式：`PixelFormat.RGBA_8888` → `ImageReader` 的 `plane.buffer`
  行跨度（rowStride）可能 > width*4，需要按 `pixelStride` 紧凑化后再传 JNI
- 脚本解释器的 Android 宿主要调无障碍手势，需把 Rust `ScriptHost` trait 用回调实现
  （JNI 回调 Kotlin 方法，注意线程附着 `AttachCurrentThread`）
