// Captura de tela autorizada (MediaProjection) com processamento adaptativo e indicador permanente.
// Só inicia após consentimento do sistema e com assistência ao vivo habilitada pelo usuário (verificado também no motor).
// Desenvolvido por Marcelo de Oliveira Lima
package com.sybero.inteligencepro.core

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.graphics.PixelFormat
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.ImageReader
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.SystemClock
import org.json.JSONObject

class CaptureService : Service() {
    companion object {
        const val EXTRA_CODE = "code"
        const val EXTRA_DATA = "data"
        const val EXTRA_LAYOUT = "layout_id"
        const val EXTRA_PROFILE = "profile"
        const val ACTION_STOP = "com.sybero.inteligencepro.STOP_CAPTURE"
        private const val CHANNEL = "sybero_capture"
        @Volatile var running = false; private set
        @Volatile var lastStatus: String = ""; private set
    }

    private var projection: MediaProjection? = null
    private var display: VirtualDisplay? = null
    private var reader: ImageReader? = null
    private var thread: HandlerThread? = null
    private var lastProcessed = 0L
    private var intervalMs = 1000L
    private var layoutId = ""

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) { stopSelf(); return START_NOT_STICKY }
        val code = intent?.getIntExtra(EXTRA_CODE, 0) ?: 0
        @Suppress("DEPRECATION") val data: Intent? = intent?.getParcelableExtra(EXTRA_DATA)
        layoutId = intent?.getStringExtra(EXTRA_LAYOUT) ?: ""
        if (data == null || layoutId.isEmpty()) { stopSelf(); return START_NOT_STICKY }
        // Indicador obrigatório: notificação de primeiro plano antes de obter a projeção.
        val notif = notification("Captura ativa — análise em ambiente autorizado")
        if (Build.VERSION.SDK_INT >= 29) startForeground(1, notif, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION) else startForeground(1, notif)
        val profile = intent?.getStringExtra(EXTRA_PROFILE) ?: "ultra_lite"
        // Perfis: resolução e frequência reduzidas em aparelhos fracos (fórmulas inalteradas).
        val (targetW, interval) = when (profile) { "performance" -> 1280 to 400L; "balanced" -> 960 to 700L; else -> 640 to 1000L }
        intervalMs = interval
        val mpm = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        val proj = mpm.getMediaProjection(code, data) ?: run { stopSelf(); return START_NOT_STICKY }
        projection = proj
        val metrics = resources.displayMetrics
        val scale = targetW.toFloat() / maxOf(metrics.widthPixels, metrics.heightPixels)
        val w = (metrics.widthPixels * scale).toInt().coerceAtLeast(160)
        val h = (metrics.heightPixels * scale).toInt().coerceAtLeast(90)
        val (vw, vh) = if (metrics.widthPixels >= metrics.heightPixels) w to h else h to w
        val ht = HandlerThread("sybero-capture", android.os.Process.THREAD_PRIORITY_BACKGROUND).also { it.start() }
        thread = ht
        val handler = Handler(ht.looper)
        proj.registerCallback(object : MediaProjection.Callback() { override fun onStop() { stopSelf() } }, handler)
        val rd = ImageReader.newInstance(vw, vh, PixelFormat.RGBA_8888, 2)
        reader = rd
        rd.setOnImageAvailableListener({ r -> process(r) }, handler)
        display = proj.createVirtualDisplay("sybero-capture", vw, vh, metrics.densityDpi, DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR, rd.surface, null, handler)
        running = true
        return START_NOT_STICKY
    }

    private fun process(r: ImageReader) {
        val img = r.acquireLatestImage() ?: return
        try {
            val now = SystemClock.elapsedRealtime()
            if (now - lastProcessed < intervalMs) return // limita processamento (sem fila de frames)
            lastProcessed = now
            val snap = DeviceProfile.snapshot(this)
            if (snap.thermal >= 4 || snap.availRamMb < 150) { lastStatus = "Pausado: aparelho quente ou com pouca memória"; return }
            val plane = img.planes[0]
            val res = JSONObject(NativeCore.analyzeRgba(plane.buffer, img.width, img.height, plane.rowStride, JSONObject().put("layout_id", layoutId).toString()))
            if (!res.optBoolean("ok")) { lastStatus = res.optString("error"); return }
            val result = res.getJSONObject("result")
            if (result.optBoolean("skipped")) return
            // Aplica somente leituras confiáveis; pendências ficam para confirmação manual no app.
            val applied = runCatching { Engine.callBlocking("vision.apply", JSONObject().put("reading", result.getJSONObject("reading"))) as JSONObject }.getOrNull()
            lastStatus = if (applied == null) "Leitura feita (sem sessão ativa)" else "Aplicado: ${applied.getJSONArray("applied").length()} · pendente: ${applied.getJSONArray("pending").length()}"
        } finally { img.close() }
    }

    private fun notification(text: String): Notification {
        val nm = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
        if (Build.VERSION.SDK_INT >= 26) nm.createNotificationChannel(NotificationChannel(CHANNEL, "Captura", NotificationManager.IMPORTANCE_LOW))
        val stop = PendingIntent.getService(this, 0, Intent(this, CaptureService::class.java).setAction(ACTION_STOP), PendingIntent.FLAG_IMMUTABLE)
        @Suppress("DEPRECATION")
        val b = if (Build.VERSION.SDK_INT >= 26) Notification.Builder(this, CHANNEL) else Notification.Builder(this)
        return b.setContentTitle(getString(com.sybero.inteligencepro.R.string.brand_name)).setContentText(text)
            .setSmallIcon(com.sybero.inteligencepro.R.drawable.ic_launcher_foreground).setOngoing(true)
            .addAction(Notification.Action.Builder(null, "Parar", stop).build()).build()
    }

    override fun onDestroy() {
        running = false
        display?.release(); reader?.close(); projection?.stop(); thread?.quitSafely()
        display = null; reader = null; projection = null; thread = null
        super.onDestroy()
    }
}
