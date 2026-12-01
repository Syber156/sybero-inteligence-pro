// Visão (mobile): análise de capturas e gravações, OCR (ML Kit), correção manual e captura ao vivo autorizada.
// Desenvolvido por Marcelo de Oliveira Lima
package com.sybero.inteligencepro.ui

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.media.projection.MediaProjectionManager
import android.net.Uri
import android.os.Build
import android.view.View
import android.widget.LinearLayout
import com.google.android.gms.tasks.Tasks
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import com.sybero.inteligencepro.R
import com.sybero.inteligencepro.core.CaptureService
import com.sybero.inteligencepro.core.DeviceProfile
import com.sybero.inteligencepro.core.Engine
import com.sybero.inteligencepro.core.NativeCore
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream

class VisionScreen(act: MainActivity) : Screen(act) {
    companion object {
        const val REQ_IMAGE = 51; const val REQ_VIDEO = 52; const val REQ_CAPTURE = 53
        var layoutId: String? = null
        var reading: JSONObject? = null
        var events = JSONArray()
        val corrections = JSONObject()
        var status = ""
        var lastImage: Uri? = null
    }

    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title("Visão"))
        root.addView(banner("Calibre layouts sobre capturas reais no Desktop Edition e transfira por backup. Leituras incertas exigem sua confirmação."))
        val body = vbox(0); root.addView(body)
        Engine.call("vision.layouts.list") { l ->
            val arr = l as JSONArray
            if (arr.length() == 0) { body.addView(text("Nenhum layout calibrado disponível. Importe um backup do Desktop Edition (Configurações › Importar backup).", secondary = true)); return@call }
            val opts = (0 until arr.length()).map { arr.getJSONObject(it).let { o -> o.getString("id") to "${o.getString("name")} · ${o.getString("validation")}" } }
            if (layoutId == null || opts.none { it.first == layoutId }) layoutId = opts.first().first
            body.addView(spinner(opts, layoutId) { layoutId = it })
            body.addView(hbox().apply {
                addView(button("Imagem", primary = true) { startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("image/*"), REQ_IMAGE) })
                addView(button("Gravação") { startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("video/*"), REQ_VIDEO) })
            })
            body.addView(captureControls())
            if (status.isNotEmpty()) body.addView(text(status, R.dimen.sy_text_secondary, secondary = true))
            reading?.let { body.addView(readingView(it)) }
            if (events.length() > 0) body.addView(eventsView())
        }
        scroll(root)
    }

    private fun captureControls(): View = with(act) {
        val p = panel()
        p.addView(section("Captura ao vivo"))
        val snap = DeviceProfile.snapshot(this)
        when {
            !Data.liveAssist -> p.addView(text("Desabilitada. Só pode ser habilitada em Configurações para ambientes onde a assistência é expressamente permitida.", R.dimen.sy_text_secondary, secondary = true))
            snap.lowRam || snap.totalRamMb < 2500 -> p.addView(text("Este aparelho não suporta captura e análise simultâneas com segurança. Use a análise de capturas/gravações após a partida.", R.dimen.sy_text_secondary, secondary = true))
            CaptureService.running -> {
                p.addView(text("Ativa · ${CaptureService.lastStatus}", R.dimen.sy_text_secondary))
                p.addView(button("Parar captura") { startService(Intent(this, CaptureService::class.java).setAction(CaptureService.ACTION_STOP)); refresh() })
            }
            else -> p.addView(button("Iniciar captura (requer consentimento do sistema)") {
                if (Build.VERSION.SDK_INT >= 33) requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 0)
                val mpm = getSystemService(Context.MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
                startActivityForResult(mpm.createScreenCaptureIntent(), REQ_CAPTURE)
            })
        }
        p
    }

    private fun readingView(r: JSONObject): View = with(act) {
        val p = panel()
        p.addView(section("Leituras"))
        val w = r.getJSONArray("warnings"); for (i in 0 until w.length()) p.addView(text("Aviso: ${w.getString(i)}", R.dimen.sy_text_secondary).apply { setTextColor(col(R.color.sy_warning)) })
        val regs = r.getJSONArray("regions")
        for (i in 0 until regs.length()) {
            val g = regs.getJSONObject(i)
            val kind = g.getString("kind"); if (kind == "text") continue
            val id = g.getString("id")
            val value = when {
                g.has("hp") && !g.isNull("hp") -> "%.1f%% (%s)".format(g.getJSONObject("hp").getDouble("pct"), g.getJSONObject("hp").getString("color"))
                g.getJSONArray("matches").length() > 0 -> g.getJSONArray("matches").getJSONArray(0).let { "${Data.speciesName(it.getString(0))} ${(it.getDouble(1) * 100).toInt()}%" }
                else -> "sem template"
            }
            val needs = g.optBoolean("needs_confirmation")
            p.addView(text("$id: $value · ${(g.getDouble("confidence") * 100).toInt()}%${if (needs) " · confirmar" else ""}", R.dimen.sy_text_secondary, mono = true).apply { if (needs) setTextColor(col(R.color.sy_warning)) })
            if (kind == "hp_bar") p.addView(input("HP % correto ($id)", corrections.optString(id, ""), number = true).apply {
                addTextChangedListener(object : android.text.TextWatcher { override fun afterTextChanged(e: android.text.Editable?) { val n = e.toString().toDoubleOrNull(); if (n == null) corrections.remove(id) else corrections.put(id, n.coerceIn(0.0, 100.0)) }
                    override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}; override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {} })
            })
            if (kind == "sprite") p.addView(hbox().apply {
                addView(autocomplete("Espécie correta ($id)", Data.species, corrections.optString(id, "")) { corrections.put(id, it) }.apply { layoutParams = LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1f) })
                addView(button("Ensinar") {
                    val label = corrections.optString(id, ""); if (label.isEmpty()) { toast("Escolha a espécie"); return@button }
                    Engine.call("vision.learn", JSONObject().put("region_id", id).put("label", label).put("layout_id", layoutId), onError = { toast(it) }) { toast("Template aprendido") }
                })
            })
        }
        p.addView(hbox().apply {
            addView(button("Ler textos (OCR)") { lastImage?.let { ocr(it) } ?: toast("Abra uma imagem") })
            addView(button("Aplicar à partida", primary = true) {
                Engine.call("vision.apply", JSONObject().put("reading", r).put("events", events).put("corrections", corrections), onError = { toast(it) }) { res ->
                    val o = res as JSONObject
                    status = "Aplicado: ${o.getJSONArray("applied").length()} · pendente: ${o.getJSONArray("pending").length()}"; refresh()
                }
            })
        })
        p
    }

    private fun eventsView(): View = with(act) {
        val p = panel()
        p.addView(section("Texto de batalha"))
        for (i in 0 until events.length()) { val e = events.getJSONObject(i)
            p.addView(text("${e.getString("event")} (${e.getString("side")}) · ${(e.getDouble("confidence") * 100).toInt()}% · ${e.getString("raw")}", R.dimen.sy_text_secondary)) }
        p
    }

    /** OCR das regiões de texto via ML Kit (Play Services). Sem disponibilidade: entrada manual no Desktop. */
    private fun ocr(uri: Uri): Unit = with(act) {
        val lay = layoutId ?: return@with
        status = "Lendo textos…"; refresh()
        Thread {
            val msg = runCatching {
                val layout = (Engine.callBlocking("vision.layouts.list") as JSONArray).let { a -> (0 until a.length()).map { a.getJSONObject(it) }.first { it.getString("id") == lay } }
                val bmp = contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it) } ?: error("imagem ilegível")
                val recognizer = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
                val lines = ArrayList<String>()
                val regs = layout.getJSONArray("regions")
                for (i in 0 until regs.length()) {
                    val g = regs.getJSONObject(i); if (g.getString("kind") != "text") continue
                    val rc = g.getJSONObject("rect")
                    val x = (rc.getDouble("x") * bmp.width).toInt().coerceIn(0, bmp.width - 1); val y = (rc.getDouble("y") * bmp.height).toInt().coerceIn(0, bmp.height - 1)
                    val w = (rc.getDouble("w") * bmp.width).toInt().coerceIn(1, bmp.width - x); val h = (rc.getDouble("h") * bmp.height).toInt().coerceIn(1, bmp.height - y)
                    val crop = Bitmap.createBitmap(bmp, x, y, w, h)
                    val res = Tasks.await(recognizer.process(InputImage.fromBitmap(crop, 0)))
                    val found = res.textBlocks.flatMap { b -> b.lines.map { it.text } }
                    if (g.getString("id") == "text") lines += found
                    else if (found.isNotEmpty()) {
                        val m = Engine.callBlocking("vision.match_name", JSONObject().put("text", found.joinToString(" ")).put("kind", "species")) as JSONArray
                        if (m.length() > 0 && m.getJSONObject(0).getDouble("score") >= 0.8) corrections.put(g.getString("id").replace(".name", ".sprite"), m.getJSONObject(0).getString("id"))
                    }
                    crop.recycle()
                }
                bmp.recycle()
                recognizer.close()
                events = Engine.callBlocking("vision.parse_text", JSONObject().put("lines", JSONArray(lines))) as JSONArray
                "OCR: ${lines.size} linha(s), ${events.length()} evento(s). Revise antes de aplicar."
            }.getOrElse { "OCR indisponível (${it.message}). Corrija manualmente." }
            runOnUiThread { status = msg; refresh() }
        }.start()
    }
}

/** Resultados de seleção de mídia e consentimento de captura. */
fun MainActivity.handleVision(requestCode: Int, resultCode: Int, data: Intent?): Boolean {
    val lay = VisionScreen.layoutId
    when (requestCode) {
        VisionScreen.REQ_IMAGE -> {
            val uri = data?.data ?: return true
            if (lay == null) return true
            VisionScreen.lastImage = uri; VisionScreen.corrections.keys().asSequence().toList().forEach { VisionScreen.corrections.remove(it) }
            Thread {
                val bytes = runCatching { contentResolver.openInputStream(uri)?.use { it.readBytes() } }.getOrNull()
                val res = if (bytes == null) null else JSONObject(NativeCore.analyzeImage(bytes, JSONObject().put("layout_id", lay).toString()))
                runOnUiThread {
                    when { res == null -> toast("Falha ao ler imagem"); !res.optBoolean("ok") -> toast(res.optString("error"))
                        else -> { VisionScreen.reading = res.getJSONObject("result").getJSONObject("reading"); VisionScreen.status = ""; refresh() } }
                }
            }.start()
        }
        VisionScreen.REQ_VIDEO -> {
            val uri = data?.data ?: return true
            if (lay == null) return true
            VisionScreen.status = "Analisando gravação…"; refresh()
            Thread {
                // Gravação processada frame a frame (1 por segundo); nenhum vídeo completo é mantido em memória.
                val msg = runCatching {
                    Engine.callBlocking("vision.sequence.reset")
                    val mmr = MediaMetadataRetriever()
                    mmr.setDataSource(this, uri)
                    val durMs = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L
                    var analyzed = 0; var skipped = 0; var last: JSONObject? = null
                    val out = ByteArrayOutputStream()
                    var t = 0L
                    while (t <= durMs) {
                        val frame = (if (Build.VERSION.SDK_INT >= 27) mmr.getScaledFrameAtTime(t * 1000, MediaMetadataRetriever.OPTION_CLOSEST_SYNC, 1280, 720)
                                     else mmr.getFrameAtTime(t * 1000, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)) ?: break
                        out.reset(); frame.compress(Bitmap.CompressFormat.JPEG, 90, out); frame.recycle()
                        val r = JSONObject(NativeCore.analyzeImage(out.toByteArray(), JSONObject().put("layout_id", lay).put("sequence", true).toString()))
                        if (r.optBoolean("ok")) { val res = r.getJSONObject("result"); if (res.optBoolean("skipped")) skipped++ else { analyzed++; last = res.getJSONObject("reading") } }
                        t += 1000
                    }
                    mmr.release()
                    VisionScreen.reading = last
                    "Gravação: $analyzed frame(s) analisado(s), $skipped repetido(s) ignorado(s)."
                }.getOrElse { "Falha na gravação: ${it.message}" }
                runOnUiThread { VisionScreen.status = msg; refresh() }
            }.start()
        }
        VisionScreen.REQ_CAPTURE -> {
            if (resultCode != android.app.Activity.RESULT_OK || data == null || lay == null) { toast("Captura não autorizada"); return true }
            val i = Intent(this, CaptureService::class.java).putExtra(CaptureService.EXTRA_CODE, resultCode).putExtra(CaptureService.EXTRA_DATA, data)
                .putExtra(CaptureService.EXTRA_LAYOUT, lay).putExtra(CaptureService.EXTRA_PROFILE, DeviceProfile.effective(Data.profile, DeviceProfile.snapshot(this)))
            if (Build.VERSION.SDK_INT >= 26) startForegroundService(i) else startService(i)
            refresh()
        }
        else -> return false
    }
    return true
}
