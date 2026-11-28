package com.potatocat.qingdian

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity

/**
 * 轻点 Android 主界面：开启无障碍/悬浮窗权限、拾取坐标、设置间隔、开始/停止连点。
 */
class MainActivity : AppCompatActivity() {

    private lateinit var statusView: TextView
    private lateinit var coordinateView: TextView
    private lateinit var intervalInput: EditText

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        title = "轻点"

        val layout = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(64, 64, 64, 64)
        }

        statusView = TextView(this).apply {
            textSize = 16f
            text = "无障碍服务未开启"
        }
        layout.addView(statusView)

        val openSettings = Button(this).apply { text = "开启无障碍服务" }
        openSettings.setOnClickListener {
            startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
        }
        layout.addView(openSettings)

        coordinateView = TextView(this).apply {
            textSize = 14f
            text = "点击坐标：屏幕中心（未拾取）"
        }
        layout.addView(coordinateView)

        val overlayButton = Button(this).apply { text = "悬浮窗拾取坐标" }
        overlayButton.setOnClickListener {
            if (!Settings.canDrawOverlays(this)) {
                startActivity(
                    Intent(
                        Settings.ACTION_MANAGE_OVERLAY_PERMISSION,
                        Uri.parse("package:$packageName")
                    )
                )
            } else {
                OverlayService.start(this)
            }
        }
        layout.addView(overlayButton)

        intervalInput = EditText(this).apply {
            hint = "点击间隔（毫秒）"
            setText("100")
        }
        layout.addView(intervalInput)

        val startButton = Button(this).apply { text = "开始连点" }
        startButton.setOnClickListener {
            val service = QingDianAccessibilityService.instance
            if (service == null) {
                statusView.text = "请先开启轻点的无障碍服务"
                return@setOnClickListener
            }
            val interval = intervalInput.text.toString().toLongOrNull() ?: 100L
            val (x, y) = clickTarget()
            service.startClicking(interval, x, y)
            refreshStatus()
        }
        layout.addView(startButton)

        val stopButton = Button(this).apply { text = "停止" }
        stopButton.setOnClickListener {
            QingDianAccessibilityService.instance?.stopClicking()
            refreshStatus()
        }
        layout.addView(stopButton)

        setContentView(layout)
    }

    override fun onResume() {
        super.onResume()
        refreshCoordinate()
        refreshStatus()
    }

    private fun clickTarget(): Pair<Float, Float> {
        val metrics = resources.displayMetrics
        val prefs = getSharedPreferences(OverlayService.PREFS, Context.MODE_PRIVATE)
        val savedX = prefs.getInt("click_x", -1)
        val savedY = prefs.getInt("click_y", -1)
        return if (savedX >= 0 && savedY >= 0) {
            savedX.toFloat() to savedY.toFloat()
        } else {
            metrics.widthPixels / 2f to metrics.heightPixels / 2f
        }
    }

    private fun refreshCoordinate() {
        val (x, y) = clickTarget()
        val prefs = getSharedPreferences(OverlayService.PREFS, Context.MODE_PRIVATE)
        val picked = prefs.getInt("click_x", -1) >= 0
        coordinateView.text = if (picked) {
            "点击坐标：($x, $y)（已拾取）"
        } else {
            "点击坐标：($x, $y)（屏幕中心，可用悬浮窗拾取）"
        }
    }

    private fun refreshStatus() {
        val service = QingDianAccessibilityService.instance
        statusView.text = when {
            service == null -> "无障碍服务未开启"
            service.isRunning -> "运行中 · 已点击 ${service.clickCount} 次"
            else -> "无障碍服务已开启（未运行）"
        }
    }
}
