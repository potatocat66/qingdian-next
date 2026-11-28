package com.potatocat.qingdian

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.PixelFormat
import android.graphics.drawable.GradientDrawable
import android.os.Build
import android.os.IBinder
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.WindowManager
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView

/**
 * 悬浮窗坐标拾取：拖动准星选择屏幕位置，点「设为点击点」保存坐标。
 *
 * 需要 SYSTEM_ALERT_WINDOW 权限；坐标保存在 SharedPreferences（qingdian/click_x, click_y）。
 */
class OverlayService : Service() {

    private lateinit var windowManager: WindowManager
    private var overlayView: View? = null
    private lateinit var coordinateView: TextView

    override fun onCreate() {
        super.onCreate()
        windowManager = getSystemService(WINDOW_SERVICE) as WindowManager
        startForeground(NOTIFICATION_ID, buildNotification())
        showOverlay()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            stopSelf()
            return START_NOT_STICKY
        }
        if (overlayView == null) showOverlay()
        return START_STICKY
    }

    override fun onDestroy() {
        overlayView?.let { view ->
            runCatching { windowManager.removeView(view) }
        }
        overlayView = null
        super.onDestroy()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    private fun buildNotification(): Notification {
        val channelId = "qingdian-overlay"
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val manager = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
            val channel = NotificationChannel(
                channelId,
                "坐标拾取",
                NotificationManager.IMPORTANCE_LOW
            ).apply { description = "悬浮窗坐标拾取运行中" }
            manager.createNotificationChannel(channel)
        }
        val builder = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(this, channelId)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(this)
        }
        return builder
            .setContentTitle("轻点 - 坐标拾取")
            .setContentText("拖动准星到目标位置，点「设为点击点」")
            .setSmallIcon(android.R.drawable.ic_menu_mylocation)
            .setOngoing(true)
            .build()
    }

    private fun showOverlay() {
        val density = resources.displayMetrics.density
        val container = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER_HORIZONTAL
            setPadding(
                (10 * density).toInt(),
                (8 * density).toInt(),
                (10 * density).toInt(),
                (8 * density).toInt()
            )
            background = GradientDrawable().apply {
                cornerRadius = 12 * density
                setColor(Color.argb(210, 15, 108, 189))
            }
        }

        val crosshair = TextView(this).apply {
            text = "＋"
            textSize = 30f
            setTextColor(Color.WHITE)
            gravity = Gravity.CENTER
        }
        container.addView(crosshair)

        coordinateView = TextView(this).apply {
            textSize = 12f
            setTextColor(Color.WHITE)
            text = "拖动到目标位置"
        }
        container.addView(coordinateView)

        val captureButton = Button(this).apply {
            text = "设为点击点"
            textSize = 12f
            setOnClickListener {
                val params = overlayView?.layoutParams as? WindowManager.LayoutParams ?: return@setOnClickListener
                val x = params.x + container.width / 2
                val y = params.y + container.height / 2
                getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit()
                    .putInt("click_x", x)
                    .putInt("click_y", y)
                    .apply()
                coordinateView.text = "已保存：($x, $y)"
            }
        }
        container.addView(captureButton)

        val params = WindowManager.LayoutParams(
            WindowManager.LayoutParams.WRAP_CONTENT,
            WindowManager.LayoutParams.WRAP_CONTENT,
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                WindowManager.LayoutParams.TYPE_APPLICATION_OVERLAY
            } else {
                @Suppress("DEPRECATION")
                WindowManager.LayoutParams.TYPE_PHONE
            },
            WindowManager.LayoutParams.FLAG_NOT_FOCUSABLE,
            PixelFormat.TRANSLUCENT
        ).apply {
            gravity = Gravity.TOP or Gravity.START
            x = resources.displayMetrics.widthPixels / 2
            y = resources.displayMetrics.heightPixels / 2
        }

        container.setOnTouchListener(object : View.OnTouchListener {
            private var startX = 0
            private var startY = 0
            private var touchX = 0f
            private var touchY = 0f

            override fun onTouch(view: View, event: MotionEvent): Boolean {
                when (event.action) {
                    MotionEvent.ACTION_DOWN -> {
                        startX = params.x
                        startY = params.y
                        touchX = event.rawX
                        touchY = event.rawY
                        return true
                    }
                    MotionEvent.ACTION_MOVE -> {
                        params.x = startX + (event.rawX - touchX).toInt()
                        params.y = startY + (event.rawY - touchY).toInt()
                        coordinateView.text = "(${params.x + container.width / 2}, ${params.y + container.height / 2})"
                        runCatching { windowManager.updateViewLayout(container, params) }
                        return true
                    }
                }
                return false
            }
        })

        runCatching {
            windowManager.addView(container, params)
            overlayView = container
        }
    }

    companion object {
        const val ACTION_STOP = "com.potatocat.qingdian.OVERLAY_STOP"
        const val PREFS = "qingdian"
        private const val NOTIFICATION_ID = 42

        fun start(context: Context) {
            val intent = Intent(context, OverlayService::class.java)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
        }
    }
}
