package com.potatocat.qingdian

import android.accessibilityservice.AccessibilityService
import android.accessibilityservice.GestureDescription
import android.graphics.Path
import android.os.Handler
import android.os.Looper
import android.view.accessibility.AccessibilityEvent

/**
 * 轻点 Android 后端：通过无障碍服务的手势 API 执行点击/长按/滑动。
 *
 * 当前能力：
 *  - 连点（间隔可调，坐标为屏幕中心或界面传入的坐标）
 *  - 单击 / 长按 / 滑动
 *
 * 尚未实现（后续轮次）：
 *  - 悬浮窗坐标拾取（Overlay 绘制准星）
 *  - MediaProjection 截屏 + 找色/找图
 *  - 键盘注入（Android 无障碍不支持全局按键，需 root 或输入法方案，届时降级说明）
 */
class QingDianAccessibilityService : AccessibilityService() {

    private val handler = Handler(Looper.getMainLooper())
    private var running = false
    private var intervalMs = 100L
    private var targetX = 0f
    private var targetY = 0f
    private var clicks = 0L

    private val clickLoop = object : Runnable {
        override fun run() {
            if (!running) return
            clickAt(targetX, targetY)
            handler.postDelayed(this, intervalMs.coerceAtLeast(10L))
        }
    }

    override fun onServiceConnected() {
        super.onServiceConnected()
        instance = this
        val metrics = resources.displayMetrics
        if (targetX == 0f && targetY == 0f) {
            targetX = metrics.widthPixels / 2f
            targetY = metrics.heightPixels / 2f
        }
    }

    override fun onAccessibilityEvent(event: AccessibilityEvent?) {
        // 目前不需要监听事件；保留空实现用于后续录制/找图
    }

    override fun onInterrupt() {
        stopClicking()
    }

    override fun onDestroy() {
        stopClicking()
        instance = null
        super.onDestroy()
    }

    fun startClicking(interval: Long, x: Float, y: Float) {
        intervalMs = interval
        targetX = x
        targetY = y
        if (running) return
        running = true
        clicks = 0
        handler.postDelayed(clickLoop, intervalMs)
    }

    fun stopClicking() {
        running = false
        handler.removeCallbacks(clickLoop)
    }

    fun clickAt(x: Float, y: Float): Boolean {
        val path = Path().apply { moveTo(x, y) }
        val gesture = GestureDescription.Builder()
            .addStroke(GestureDescription.StrokeDescription(path, 0, 30))
            .build()
        return dispatchGesture(gesture, null, null)
    }

    fun longPressAt(x: Float, y: Float, durationMs: Long = 500): Boolean {
        val path = Path().apply { moveTo(x, y) }
        val gesture = GestureDescription.Builder()
            .addStroke(GestureDescription.StrokeDescription(path, 0, durationMs))
            .build()
        return dispatchGesture(gesture, null, null)
    }

    fun swipe(fromX: Float, fromY: Float, toX: Float, toY: Float, durationMs: Long = 300): Boolean {
        val path = Path().apply {
            moveTo(fromX, fromY)
            lineTo(toX, toY)
        }
        val gesture = GestureDescription.Builder()
            .addStroke(GestureDescription.StrokeDescription(path, 0, durationMs))
            .build()
        return dispatchGesture(gesture, null, null)
    }

    val isRunning: Boolean get() = running
    val clickCount: Long get() = clicks

    companion object {
        @Volatile
        var instance: QingDianAccessibilityService? = null
            private set

        val isConnected: Boolean get() = instance != null
    }
}
