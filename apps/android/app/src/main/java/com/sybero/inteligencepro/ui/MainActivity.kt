// Sybero Inteligence Pro — Mobile Edition: atividade única, navegação inferior (Início, Batalha, Times, Mais).
// Desenvolvido por Marcelo de Oliveira Lima
package com.sybero.inteligencepro.ui

import android.app.Activity
import android.os.Bundle
import android.view.View
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import com.sybero.inteligencepro.R
import com.sybero.inteligencepro.core.DeviceProfile
import com.sybero.inteligencepro.core.Engine
import org.json.JSONArray
import org.json.JSONObject

/** Cache leve de dados do motor (carregado sob demanda). */
object Data {
    var species: List<Pair<String, String>> = emptyList()
    var speciesAbilities: Map<String, List<String>> = emptyMap()
    var items: List<Pair<String, String>> = emptyList()
    var natures: List<Pair<String, String>> = emptyList()
    var moveNames: Map<String, String> = emptyMap()
    var abilityNames: Map<String, String> = emptyMap()
    var info: JSONObject = JSONObject()
    var profile = "ultra_lite"
    var liveAssist = false
    fun speciesName(id: String) = species.firstOrNull { it.first == id }?.second ?: id
    fun moveName(id: String) = moveNames[id] ?: id

    fun loadBlocking() {
        info = Engine.callBlocking("app.info") as JSONObject
        val sp = Engine.callBlocking("data.species_search", JSONObject().put("limit", 5000)) as JSONArray
        val list = ArrayList<Pair<String, String>>(); val ab = HashMap<String, List<String>>()
        for (i in 0 until sp.length()) { val o = sp.getJSONObject(i); if (!o.optBoolean("is_mega")) list += o.getString("id") to o.getString("name")
            ab[o.getString("id")] = o.getJSONArray("abilities").let { a -> (0 until a.length()).map { a.getString(it) } } }
        species = list; speciesAbilities = ab
        items = (Engine.callBlocking("data.items") as JSONArray).pairs()
        natures = (Engine.callBlocking("data.natures") as JSONArray).pairs()
        abilityNames = (Engine.callBlocking("data.abilities") as JSONArray).pairs().toMap()
        moveNames = (Engine.callBlocking("data.moves") as JSONArray).pairs().toMap()
        profile = Engine.callBlocking("settings.get", JSONObject().put("key", "profile")) as? String ?: profile
        liveAssist = Engine.callBlocking("settings.get", JSONObject().put("key", "live_assist_authorized")) == "true"
    }
    private fun JSONArray.pairs() = (0 until length()).map { getJSONObject(it).let { o -> o.getString("id") to o.getString("name") } }
}

abstract class Screen(val act: MainActivity) {
    abstract fun build(): View
    fun scroll(content: View): View = ScrollView(act).apply { isFillViewport = true; addView(content) }
}

class MainActivity : Activity() {
    private lateinit var host: FrameLayout
    private lateinit var tabs: List<TextView>
    private var current = 0
    private val stack = ArrayList<Screen>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)
        host = findViewById(R.id.host)
        tabs = listOf(R.id.tab_home, R.id.tab_battle, R.id.tab_teams, R.id.tab_more).map { findViewById(it) }
        tabs.forEachIndexed { i, t -> t.setOnClickListener { select(i) } }
        host.addView(text(getString(R.string.loading), secondary = true).apply { setPadding(dp(24), dp(24), dp(24), dp(24)) })
        Thread {
            val err = try {
                if (!Engine.ready) Engine.init(filesDir.absolutePath + "/sybero.db")
                Data.loadBlocking()
                if (Engine.callBlocking("settings.get", JSONObject().put("key", "profile")) == null) {
                    val rec = DeviceProfile.recommended(DeviceProfile.snapshot(this))
                    Engine.callBlocking("settings.set", JSONObject().put("key", "profile").put("value", rec)); Data.profile = rec
                }
                null
            } catch (e: Throwable) { e.message ?: e.toString() }
            runOnUiThread { if (err != null) showFatal(err) else select(savedInstanceState?.getInt("tab") ?: 0) }
        }.start()
    }

    override fun onSaveInstanceState(out: Bundle) { super.onSaveInstanceState(out); out.putInt("tab", current) }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        // Pressão de memória: cancela análise em andamento e libera telas empilhadas.
        if (level >= TRIM_MEMORY_RUNNING_LOW) { Engine.cancelAnalysis(); if (stack.size > 1) stack.subList(0, stack.size - 1).clear() }
    }

    private fun showFatal(msg: String) {
        host.removeAllViews()
        host.addView(vbox(24).apply { addView(title(getString(R.string.engine_error))); addView(text(msg, secondary = true)) })
    }

    fun select(i: Int) {
        current = i
        tabs.forEachIndexed { k, t -> t.setTextColor(col(if (k == i) R.color.sy_primary_text else R.color.sy_text_secondary)) }
        stack.clear()
        show(when (i) { 0 -> HomeScreen(this); 1 -> BattleScreen(this); 2 -> TeamsScreen(this); else -> MoreScreen(this) })
    }

    fun push(s: Screen) { show(s) }
    private fun show(s: Screen) { stack += s; host.removeAllViews(); host.addView(s.build()) }
    fun refresh() { stack.lastOrNull()?.let { host.removeAllViews(); host.addView(it.build()) } }

    @Deprecated("Navegação legada compatível com Android 8")
    override fun onBackPressed() {
        if (stack.size > 1) { stack.removeAt(stack.size - 1); host.removeAllViews(); host.addView(stack.last().build()) }
        else @Suppress("DEPRECATION") super.onBackPressed()
    }

    @Deprecated("API de resultado compatível com Android 8")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: android.content.Intent?) {
        @Suppress("DEPRECATION") super.onActivityResult(requestCode, resultCode, data)
        if (handleVision(requestCode, resultCode, data)) return
        val uri = data?.data
        if (resultCode == RESULT_OK && uri != null) handleDocument(requestCode, uri)
    }

    fun toast(msg: String) = android.widget.Toast.makeText(this, msg, android.widget.Toast.LENGTH_SHORT).show()
}

class HomeScreen(act: MainActivity) : Screen(act) {
    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title(getString(R.string.brand_name)))
        root.addView(text(getString(R.string.brand_slogan), secondary = true))
        val ds = Data.info.optJSONObject("dataset") ?: JSONObject()
        if (ds.optString("validation") != "verified") root.addView(banner(getString(R.string.data_unverified)).apply { (layoutParams as LinearLayout.LayoutParams).topMargin = dp(12) })
        val p = panel()
        p.addView(text("Dataset: ${ds.optString("dataset_id")}", mono = true))
        p.addView(text("Fonte: ${ds.optString("source")}", R.dimen.sy_text_secondary, secondary = true))
        p.addView(text("Validação: ${ds.optString("validation")}", R.dimen.sy_text_secondary, secondary = true))
        val snap = DeviceProfile.snapshot(this)
        p.addView(text("Perfil: ${Data.profile} (efetivo: ${DeviceProfile.effective(Data.profile, snap)}) · RAM ${snap.totalRamMb} MB · ${snap.cores} núcleos", R.dimen.sy_text_secondary, secondary = true))
        root.addView(p)
        val counts = text("…", secondary = true)
        root.addView(panel().apply { addView(counts) })
        Engine.call("team.list") { t -> Engine.call("history.stats") { h -> counts.text = "Times salvos: ${(t as JSONArray).length()} · Partidas: ${(h as JSONObject).optInt("total")}" } }
        root.addView(hbox().apply {
            addView(button("Nova partida", primary = true) { select(1) })
            addView(button("Times") { select(2) })
        })
        scroll(root)
    }
}
