// "Mais" (mobile): Inventário, Calculadora de dano, Velocidade, Meta, Histórico, Configurações e Sobre.
// Desenvolvido por Marcelo de Oliveira Lima
package com.sybero.inteligencepro.ui

import android.app.AlertDialog
import android.content.Intent
import android.view.View
import android.widget.LinearLayout
import com.sybero.inteligencepro.R
import com.sybero.inteligencepro.core.DeviceProfile
import com.sybero.inteligencepro.core.Engine
import org.json.JSONArray
import org.json.JSONObject

class MoreScreen(act: MainActivity) : Screen(act) {
    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title("Mais"))
        val entries = listOf<Pair<Pair<String, String>, () -> Screen>>(
            ("Inventário" to "Seus Pokémon cadastrados") to { InventoryScreen(act) },
            ("Calculadora de dano" to "Dano, distribuição e chance de KO") to { DamageScreen(act) },
            ("Visão" to "Capturas, gravações, OCR e captura autorizada") to { VisionScreen(act) },
            ("Meta atual" to "Dados importados de fontes autorizadas") to { MetaScreen(act) },
            ("Treinamento" to "Revisão de decisões, cenários e evolução") to { TrainingScreen(act) },
            ("Histórico" to "Partidas e taxas observadas") to { HistoryScreen(act) },
            ("Configurações" to "Desempenho, conformidade e backup") to { SettingsScreen(act) },
        )
        root.addView(list(entries.map { it.first }) { i -> push(entries[i].second()) })
        scroll(root)
    }
}

class InventoryScreen(act: MainActivity) : Screen(act) {
    private var page = 0
    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title("Inventário"))
        root.addView(button("Adicionar", primary = true) { edit(null) })
        val holder = vbox(0); root.addView(holder)
        Engine.call("inventory.list", JSONObject().put("filter", JSONObject().put("limit", 50).put("offset", page * 50))) { r ->
            val a = r as JSONArray
            if (a.length() == 0) { holder.addView(text("Nenhum Pokémon cadastrado.", secondary = true)); return@call }
            val items = (0 until a.length()).map { a.getJSONObject(it) }
            holder.addView(list(items.map { val s = it.getJSONObject("set"); Data.speciesName(s.getString("species")) to (Data.abilityNames[s.optString("ability")] ?: "") + " · " + (if (it.optBoolean("available", true)) "disponível" else "indisponível") }) { i -> edit(items[i]) })
            holder.addView(hbox().apply {
                if (page > 0) addView(button("Anterior") { page--; refresh() })
                if (a.length() == 50) addView(button("Próxima") { page++; refresh() })
            })
        }
        scroll(root)
    }

    private fun edit(m: JSONObject?): Unit = with(act) {
        val set = m?.getJSONObject("set") ?: JSONObject().put("species", "").put("moves", JSONArray()).put("sp", JSONObject())
        val notes = input("Observações", m?.optString("notes") ?: "")
        AlertDialog.Builder(this).setView(android.widget.ScrollView(this).apply { addView(vbox().apply { addView(setEditor(set)); addView(notes) }) })
            .setPositiveButton("Salvar") { _, _ ->
                if (set.optString("species").isEmpty()) return@setPositiveButton
                val mon = JSONObject().put("id", m?.optString("id") ?: "").put("set", cleanSet(set)).put("notes", notes.text.toString()).put("available", true).put("resources_needed", JSONArray())
                Engine.call("inventory.upsert", JSONObject().put("mon", mon), onError = { toast(it) }) { refresh() }
            }
            .apply { if (m != null) setNeutralButton("Excluir") { _, _ -> Engine.call("inventory.delete", JSONObject().put("id", m.getString("id"))) { refresh() } } }
            .setNegativeButton("Cancelar", null).show()
        Unit
    }
}

class DamageScreen(act: MainActivity) : Screen(act) {
    private val atk = JSONObject().put("species", "").put("moves", JSONArray()).put("sp", JSONObject())
    private val def = JSONObject().put("species", "").put("moves", JSONArray()).put("sp", JSONObject())
    private var format = "doubles"; private var weather = ""; private var spread = false
    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title("Calculadora de dano"))
        root.addView(section("Atacante")); root.addView(setEditor(atk))
        root.addView(section("Defensor")); root.addView(setEditor(def))
        root.addView(spinner(listOf("singles" to "Singles", "doubles" to "Doubles"), format) { format = it })
        root.addView(spinner(listOf("" to "Sem clima", "Sun" to "Sol", "Rain" to "Chuva", "Sand" to "Areia", "Snow" to "Neve"), weather) { weather = it })
        root.addView(button("Golpe em área: ${if (spread) "sim" else "não"}") { spread = !spread; refresh() })
        val out = vbox(0)
        root.addView(button("Calcular (golpe 1 do atacante)", primary = true) {
            cleanSet(atk); cleanSet(def)
            val mv = atk.getJSONArray("moves").optString(0, "")
            if (mv.isEmpty()) { toast("Defina o golpe 1"); return@button }
            val p = JSONObject().put("format", format).put("move", mv).put("attacker", JSONObject().put("set", atk)).put("defender", JSONObject().put("set", def))
                .put("field", JSONObject().put("weather", if (weather.isEmpty()) JSONObject.NULL else weather).put("spread", spread).put("doubles", format == "doubles"))
            Engine.call("calc.damage", p, onError = { toast(it) }) { r -> out.removeAllViews(); val d = r as JSONObject
                out.addView(panel().apply {
                    addView(text("${d.getInt("min")}–${d.getInt("max")} HP (${d.getDouble("min_pct")}–${d.getDouble("max_pct")}%)", R.dimen.sy_text_subtitle, bold = true, mono = true))
                    val ko = d.getJSONObject("ko").getJSONArray("by_hits")
                    for (k in 0 until ko.length()) addView(text("KO em ${k + 1} uso(s): ${"%.1f".format(ko.getDouble(k) * 100)}%", mono = true))
                    addView(text("Efetividade ×${d.getDouble("effectiveness")} · precisão ${(d.getDouble("accuracy") * 100).toInt()}%", R.dimen.sy_text_secondary, secondary = true))
                    val n = d.getJSONArray("notes"); for (k in 0 until n.length()) addView(text(n.getString(k), R.dimen.sy_text_secondary, secondary = true))
                }) }
        })
        root.addView(out)
        scroll(root)
    }
}

class MetaScreen(act: MainActivity) : Screen(act) {
    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title("Meta atual"))
        val holder = vbox(0); root.addView(holder)
        Engine.call("meta.top", JSONObject().put("format", "doubles").put("limit", 30)) { r -> val m = r as JSONObject
            if (!m.optBoolean("available")) { holder.addView(banner(m.optString("message"))); return@call }
            val info = m.getJSONObject("info"); holder.addView(text("${info.optString("source")} · ${info.optString("period")} · ${info.optString("quality")}", R.dimen.sy_text_secondary, secondary = true))
            val top = m.getJSONArray("top")
            holder.addView(list((0 until top.length()).map { val e = top.getJSONArray(it); "${it + 1}. ${Data.speciesName(e.getString(0))}" to "uso ${"%.1f".format(e.getDouble(1) * 100)}%" }) {})
        }
        root.addView(text("Importe datasets de meta pelo Desktop Edition ou via backup.", R.dimen.sy_text_secondary, secondary = true))
        scroll(root)
    }
}

class HistoryScreen(act: MainActivity) : Screen(act) {
    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title("Histórico"))
        val holder = vbox(0); root.addView(holder)
        Engine.call("history.list", JSONObject().put("limit", 100)) { r -> val a = r as JSONArray
            if (a.length() == 0) { holder.addView(text("Nenhuma partida registrada.", secondary = true)); return@call }
            holder.addView(list((0 until a.length()).map { val h = a.getJSONObject(it); (if (h.getString("result") == "win") "Vitória" else "Derrota") + " · " + h.getString("format") to
                h.getJSONArray("opponents").let { o -> (0 until o.length()).joinToString(", ") { k -> Data.speciesName(o.getString(k)) } } }) {})
        }
        scroll(root)
    }
}

class SettingsScreen(act: MainActivity) : Screen(act) {
    companion object { const val REQ_EXPORT = 41; const val REQ_IMPORT = 42 }
    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title("Configurações"))
        val snap = DeviceProfile.snapshot(this)
        root.addView(section("Desempenho"))
        root.addView(text("Recomendado para este aparelho: ${DeviceProfile.recommended(snap)} · RAM ${snap.totalRamMb} MB, ${snap.cores} núcleos, bateria ${snap.batteryPct}%", R.dimen.sy_text_secondary, secondary = true))
        root.addView(spinner(listOf("ultra_lite" to "Ultra Lite", "balanced" to "Balanced", "performance" to "Performance"), Data.profile) { p ->
            if (p != Data.profile) Engine.call("settings.set", JSONObject().put("key", "profile").put("value", p)) { Data.profile = p }
        })
        root.addView(text("Perfis reduzem profundidade e paralelismo; nunca alteram fórmulas ou regras. O perfil é rebaixado automaticamente sob calor, bateria baixa ou pouca memória.", R.dimen.sy_text_secondary, secondary = true))
        root.addView(section("Conformidade"))
        root.addView(text(getString(R.string.compliance_live), R.dimen.sy_text_secondary))
        root.addView(button(if (Data.liveAssist) "Desabilitar assistência ao vivo" else "Habilitar assistência ao vivo") {
            if (Data.liveAssist) setLive(false) else AlertDialog.Builder(this).setTitle("Ambiente autorizado").setMessage(getString(R.string.compliance_confirm))
                .setPositiveButton("Confirmo") { _, _ -> setLive(true) }.setNegativeButton("Cancelar", null).show()
        })
        root.addView(section("Dados"))
        root.addView(hbox().apply {
            addView(button("Exportar backup") { startActivityForResult(Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/json").putExtra(Intent.EXTRA_TITLE, "sybero-backup.json"), REQ_EXPORT) })
            addView(button("Importar backup") { startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/json"), REQ_IMPORT) })
        })
        root.addView(button("Excluir histórico e sessões") {
            AlertDialog.Builder(this).setMessage("Excluir histórico e sessões? Não pode ser desfeito.").setPositiveButton("Excluir") { _, _ -> Engine.call("history.delete_all") { toast("Excluído") } }.setNegativeButton("Cancelar", null).show()
        })
        root.addView(section("Sobre"))
        root.addView(text("${getString(R.string.brand_mobile_edition)} · v${getString(R.string.brand_version)}", R.dimen.sy_text_secondary))
        root.addView(text(getString(R.string.brand_author_signature), R.dimen.sy_text_secondary, secondary = true))
        root.addView(text("Dados de referência: Pokémon Showdown (MIT). Não afiliado aos detentores da marca Pokémon.", R.dimen.sy_text_secondary, secondary = true))
        scroll(root)
    }

    private fun setLive(v: Boolean) = Engine.call("settings.set", JSONObject().put("key", "live_assist_authorized").put("value", v.toString())) { Data.liveAssist = v; act.refresh() }
}

/** Tratamento de resultados do Storage Access Framework (backup sem servidor). */
fun MainActivity.handleDocument(requestCode: Int, uri: android.net.Uri) {
    when (requestCode) {
        SettingsScreen.REQ_EXPORT -> Engine.call("backup.export", onError = { toast(it) }) { b ->
            Thread { runCatching { contentResolver.openOutputStream(uri)?.use { it.write((b as JSONObject).toString(2).toByteArray()) } }
                .onSuccess { runOnUiThread { toast("Backup exportado") } }.onFailure { runOnUiThread { toast(it.message ?: "erro") } } }.start()
        }
        SettingsScreen.REQ_IMPORT -> Thread {
            val txt = runCatching { contentResolver.openInputStream(uri)?.use { it.readBytes().toString(Charsets.UTF_8) } }.getOrNull()
            runOnUiThread {
                if (txt == null) toast("Falha ao ler arquivo")
                else {
                    val json = runCatching { JSONObject(txt) }.getOrNull()
                    if (json == null) toast("Arquivo inválido") else Engine.call("backup.import", JSONObject().put("backup", json), onError = { toast(it) }) { toast("Backup importado") }
                }
            }
        }.start()
    }
}
