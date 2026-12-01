// Ponte JNI com o motor Rust (libsybero_native.so). Desenvolvido por Marcelo de Oliveira Lima
package com.sybero.inteligencepro.core

import android.os.Handler
import android.os.Looper
import org.json.JSONObject
import java.util.concurrent.Executors

object NativeCore {
    init { System.loadLibrary("sybero_native") }
    @JvmStatic external fun init(dbPath: String): String
    @JvmStatic external fun call(request: String): String
    @JvmStatic external fun cancel()
    /** Imagem codificada (PNG/JPEG) — análise de capturas e frames de gravações. */
    @JvmStatic external fun analyzeImage(bytes: ByteArray, params: String): String
    /** Frame RGBA de captura ao vivo (ByteBuffer direto do ImageReader). Exige autorização no motor. */
    @JvmStatic external fun analyzeRgba(buffer: java.nio.ByteBuffer, width: Int, height: Int, rowStride: Int, params: String): String
}

class EngineError(msg: String) : Exception(msg)

/** Cliente do motor: chamadas fora da thread principal, resultados entregues na UI thread. */
object Engine {
    private val io = Executors.newSingleThreadExecutor { r -> Thread(r, "sybero-io").apply { priority = Thread.NORM_PRIORITY - 1 } }
    private val analysis = Executors.newSingleThreadExecutor { r -> Thread(r, "sybero-analysis").apply { priority = Thread.MIN_PRIORITY + 1 } }
    private val main = Handler(Looper.getMainLooper())
    @Volatile var ready = false; private set

    fun init(dbPath: String) {
        val r = JSONObject(NativeCore.init(dbPath))
        if (!r.optBoolean("ok")) throw EngineError(r.optString("error", "falha ao iniciar motor"))
        ready = true
    }

    /** Chamada síncrona (usar apenas fora da UI thread). */
    fun callBlocking(method: String, params: JSONObject = JSONObject()): Any? {
        val req = JSONObject().put("method", method).put("params", params).toString()
        val r = JSONObject(NativeCore.call(req))
        if (!r.optBoolean("ok")) throw EngineError(r.optString("error", "erro"))
        return if (r.isNull("result")) null else r.get("result")
    }

    fun call(method: String, params: JSONObject = JSONObject(), heavy: Boolean = false, onError: (String) -> Unit = {}, onOk: (Any?) -> Unit) {
        (if (heavy) analysis else io).execute {
            try { val v = callBlocking(method, params); main.post { onOk(v) } }
            catch (e: Exception) { main.post { onError(e.message ?: e.toString()) } }
        }
    }

    fun cancelAnalysis() = NativeCore.cancel()
}
