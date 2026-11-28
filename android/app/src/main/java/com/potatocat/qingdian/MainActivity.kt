package com.potatocat.qingdian

import android.content.Intent
import android.os.Bundle
import android.provider.Settings
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity

/** 轻点 Android 主界面：开启无障碍权限、设置间隔、开始/停止连点。 */
class MainActivity : AppCompatActivity() {

    private lateinit var statusView: TextView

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

        val intervalInput = EditText(this).apply {
            hint = "点击间隔（毫秒）"
            setText("100")
        }
        layout.addView(intervalInput)

        val startButton = Button(this).apply { text = "开始连点（屏幕中心）" }
        startButton.setOnClickListener {
            val service = QingDianAccessibilityService.instance
            if (service == null) {
                statusView.text = "请先开启轻点的无障碍服务"
                return@setOnClickListener
            }
            val interval = intervalInput.text.toString().toLongOrNull() ?: 100L
            val metrics = resources.displayMetrics
            service.startClicking(interval, metrics.widthPixels / 2f, metrics.heightPixels / 2f)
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
        refreshStatus()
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
