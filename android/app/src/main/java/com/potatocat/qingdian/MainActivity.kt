package com.potatocat.qingdian

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Bundle
import android.provider.Settings
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView
import androidx.activity.result.contract.ActivityResultContracts
import androidx.appcompat.app.AppCompatActivity

/**
 * 轻点 Android 主界面：
 * 无障碍手势点击、悬浮窗坐标拾取、MediaProjection 截屏找色。
 */
class MainActivity : AppCompatActivity() {

    private lateinit var statusView: TextView
    private lateinit var coordinateView: TextView
    private lateinit var intervalInput: EditText
    private lateinit var colorInput: EditText
    private lateinit var toleranceInput: EditText

    private val captureLauncher = registerForActivityResult(
        ActivityResultContracts.StartActivityForResult()
    ) { result ->
        val data = result.data
        if (result.resultCode == Activity.RESULT_OK && data != null) {
            ScreenCaptureService.start(this, result.resultCode, data)
            statusView.text = "屏幕截取已启动，可以找色了"
        } else {
            statusView.text = "未授权屏幕截取"
        }
    }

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

        val captureButton = Button(this).apply { text = "授权屏幕截取（找色用）" }
        captureButton.setOnClickListener {
            val manager = getSystemService(MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
            captureLauncher.launch(manager.createScreenCaptureIntent())
        }
        layout.addView(captureButton)

        colorInput = EditText(this).apply {
            hint = "目标颜色（如 #FF0000）"
            setText("#FF0000")
        }
        layout.addView(colorInput)

        toleranceInput = EditText(this).apply {
            hint = "颜色容差（0-255）"
            setText("10")
        }
        layout.addView(toleranceInput)

        val findColorButton = Button(this).apply { text = "截屏找色并设为点击点" }
        findColorButton.setOnClickListener {
            val service = ScreenCaptureService.instance
            if (service == null) {
                statusView.text = "请先授权屏幕截取"
                return@setOnClickListener
            }
            val hex = colorInput.text.toString().trim().removePrefix("#")
            val rgb = runCatching { Integer.parseInt(hex, 16) }.getOrNull()
            if (rgb == null) {
                statusView.text = "颜色格式错误，应如 #FF0000"
                return@setOnClickListener
            }
            val tolerance = toleranceInput.text.toString().toIntOrNull() ?: 10
            val found = service.findColor(0xFF000000.toInt() or rgb, tolerance)
            if (found == null) {
                statusView.text = "未找到该颜色（可加大容差后重试）"
            } else {
                getSharedPreferences(OverlayService.PREFS, Context.MODE_PRIVATE).edit()
                    .putInt("click_x", found.first)
                    .putInt("click_y", found.second)
                    .apply()
                coordinateView.text = "点击坐标：(${found.first}, ${found.second})（找色）"
                statusView.text = "找到颜色：(${found.first}, ${found.second})"
            }
        }
        layout.addView(findColorButton)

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
            "点击坐标：($x, $y)（已设置）"
        } else {
            "点击坐标：($x, $y)（屏幕中心，可用悬浮窗或找色设置）"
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
