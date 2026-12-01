// Batalha (mobile): sessão isolada, ativos, HP, clima, melhor ação, alvo, alternativa, risco e detalhes expansíveis.
// Desenvolvido por Marcelo de Oliveira Lima
package com.sybero.inteligencepro.ui

import android.app.AlertDialog
import android.view.View
import android.widget.LinearLayout
import android.widget.SeekBar
import com.sybero.inteligencepro.R
import com.sybero.inteligencepro.core.DeviceProfile
import com.sybero.inteligencepro.core.Engine
import org.json.JSONArray
import org.json.JSONObject

class BattleScreen(act: MainActivity) : Screen(act) {
    companion object { var lastRec: JSONObject? = null; var expanded = false }

    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title("Batalha"))
        root.addView(banner(getString(R.string.compliance_live)))
        val body = vbox(0)
        root.addView(body)
        Engine.call("session.get") { s ->
            val sess = s as? JSONObject
            if (sess == null || sess.optString("status") == "Finished") startView(body) else sessionView(body, sess)
        }
        scroll(root)
    }

    private fun startView(body: LinearLayout): Unit = with(act) {
        body.removeAllViews()
        var format = "doubles"; var teamId: String? = null
        val p = panel()
        p.addView(section("Nova partida"))
        p.addView(spinner(listOf("singles" to "Singles", "doubles" to "Doubles"), format) { format = it })
        Engine.call("team.list") { t ->
            val arr = t as JSONArray
            if (arr.length() == 0) { p.addView(text("Nenhum time salvo. Crie um na aba Times.", secondary = true)); return@call }
            val opts = (0 until arr.length()).map { arr.getJSONObject(it).let { o -> o.getString("id") to "${o.getString("name")} (v${o.getInt("version")})" } }
            teamId = opts.first().first
            p.addView(spinner(opts, teamId) { teamId = it })
            p.addView(button("Iniciar", primary = true) {
                Engine.call("session.start", JSONObject().put("format", format).put("team_id", teamId), onError = { toast(it) }) { s -> lastRec = null; sessionView(body, s as JSONObject) }
            })
        }
        body.addView(p)
    }

    private fun sessionView(body: LinearLayout, s: JSONObject): Unit = with(act) {
        body.removeAllViews()
        val sets = s.getJSONObject("team").getJSONArray("sets")
        val mine = s.getJSONArray("mine")
        val opp = s.getJSONArray("opponent")
        val field = s.getJSONObject("field")
        val slots = if (s.optString("format") == "doubles") 2 else 1
        body.addView(text("${s.optString("format")} · turno ${s.optInt("turn")}", secondary = true, mono = true))

        // Adversário
        val po = panel(); po.addView(section("Adversário"))
        if (opp.length() == 0) po.addView(text("Informe os Pokémon revelados.", secondary = true))
        for (i in 0 until opp.length()) { val o = opp.getJSONObject(i); po.addView(monRow(o.getString("species"), o.optDouble("hp_pct", 100.0), o.optInt("active_slot", -1).takeIf { !o.isNull("active_slot") }) { editOpp(body, opp, i, slots) }) }
        po.addView(button("+ Revelado") { val o = JSONObject().put("species", "").put("hp_pct", 100.0).put("revealed_moves", JSONArray()); opp.put(o); editOpp(body, opp, opp.length() - 1, slots) })
        body.addView(po)

        // Próprio
        val pm = panel(); pm.addView(section("Seu lado"))
        for (i in 0 until mine.length()) { val m = mine.getJSONObject(i); if (!m.optBoolean("brought", true)) continue
            pm.addView(monRow(sets.getJSONObject(m.getInt("index")).getString("species"), m.optDouble("hp_pct", 100.0), if (m.isNull("active_slot")) null else m.getInt("active_slot")) { editMine(body, mine, i, slots) }) }
        body.addView(pm)

        // Clima (essencial no mobile)
        val pf = panel(); pf.addView(section("Clima e campo"))
        pf.addView(spinner(listOf("" to "Sem clima", "Sun" to "Sol", "Rain" to "Chuva", "Sand" to "Areia", "Snow" to "Neve"), field.optString("weather", "").let { if (field.isNull("weather")) "" else it }) { w ->
            val cur = if (field.isNull("weather")) "" else field.optString("weather")
            if (w != cur) { field.put("weather", if (w.isEmpty()) JSONObject.NULL else w); update(body, JSONObject().put("field", field)) }
        })
        pf.addView(hbox().apply {
            for ((k, label) in listOf("trick_room" to "Trick Room", "my_tailwind" to "Tailwind meu", "opp_tailwind" to "Tailwind adv.")) {
                addView(button((if (field.optBoolean(k)) "✓ " else "") + label) { field.put(k, !field.optBoolean(k)); update(body, JSONObject().put("field", field)) })
            }
        })
        body.addView(pf)

        // Recomendação
        val pr = panel(accent = true)
        val status = text("", R.dimen.sy_text_secondary, secondary = true)
        val recBox = vbox(0)
        pr.addView(hbox().apply {
            addView(button("Analisar", primary = true) { analyze(status, recBox) })
            addView(button("Cancelar") { Engine.cancelAnalysis() })
        })
        pr.addView(status); pr.addView(recBox)
        lastRec?.let { renderRec(recBox, it) }
        body.addView(pr)

        body.addView(button("Registrar turno") {
            // Antes de atualizar HP/campo: o motor guarda as observações do momento da decisão.
            pickChoices(s, "Registrar turno") { choices, oppText ->
                val rec = JSONObject().put("turn", s.optInt("turn") + 1).put("at_ms", 0).put("my_actions", JSONArray().put(choicesLabel(s, choices)))
                    .put("opp_actions", if (oppText.isEmpty()) JSONArray() else JSONArray().put(oppText)).put("notes", JSONArray()).put("my_choices", choices)
                update(body, JSONObject().put("turn_record", rec))
            }
        })
        body.addView(hbox().apply {
            addView(button("Vitória") { finish(body, "win") })
            addView(button("Derrota") { finish(body, "loss") })
            addView(button("Nova") { startView(body) })
        })
    }

    private fun monRow(species: String, hp: Double, slot: Int?, onClick: () -> Unit): View = with(act) {
        vbox(4).apply {
            minimumHeight = dp(48)
            setOnClickListener { onClick() }
            addView(hbox().apply {
                addView(text(if (slot == null) "Reserva  " else "Ativo ${slot + 1}  ", R.dimen.sy_text_secondary, secondary = true))
                addView(text(Data.speciesName(species).ifEmpty { "?" }, bold = true))
                addView(text("  ${hp.toInt()}%", mono = true))
            })
            addView(meter(hp / 100.0))
        }
    }

    private fun update(body: LinearLayout, patch: JSONObject) {
        lastRec = null
        Engine.call("session.update", patch, onError = { act.toast(it) }) { s -> sessionView(body, s as JSONObject) }
    }

    private fun analyze(status: android.widget.TextView, box: LinearLayout): Unit = with(act) {
        val profile = DeviceProfile.effective(Data.profile, DeviceProfile.snapshot(this))
        status.text = "Analisando (perfil $profile)…"
        box.removeAllViews()
        Engine.call("session.recommend", JSONObject().put("profile", profile), heavy = true, onError = { status.text = it }) { r ->
            val rec = r as JSONObject
            lastRec = rec
            status.text = "${rec.optLong("simulations")} simulações · ${rec.optLong("elapsed_ms")} ms"
            renderRec(box, rec)
        }
    }

    private fun renderRec(box: LinearLayout, rec: JSONObject): Unit = with(act) {
        box.removeAllViews()
        val best = rec.getJSONObject("best")
        box.addView(text("Melhor ação estimada", R.dimen.sy_text_secondary, secondary = true))
        box.addView(text(best.getString("label"), R.dimen.sy_text_subtitle, bold = true))
        val dmg = best.getJSONArray("damage")
        if (dmg.length() > 0) { val d = dmg.getJSONObject(0)
            box.addView(text("Alvo: ${d.getString("target")} · ${d.optDouble("min_pct").toInt()}–${d.optDouble("max_pct").toInt()}%" + (if (d.isNull("ko_chance")) "" else " · KO ${(d.optDouble("ko_chance") * 100).toInt()}%"), mono = true)) }
        rec.optJSONObject("second")?.let { box.addView(text("Alternativa: ${it.getString("label")}", R.dimen.sy_text_secondary)) }
        val risks = rec.getJSONArray("risks")
        box.addView(text(if (risks.length() == 0) "Sem riscos de KO ≥ 25% identificados" else "Risco: ${risks.getString(0)}", R.dimen.sy_text_secondary).apply { setTextColor(col(if (risks.length() == 0) R.color.sy_text_secondary else R.color.sy_danger_text)) })
        val conf = rec.getJSONObject("confidence")
        box.addView(text("Confiança ${(conf.optDouble("overall") * 100).toInt()}%", R.dimen.sy_text_secondary, secondary = true))
        val details = vbox(0).apply { visibility = if (expanded) View.VISIBLE else View.GONE }
        box.addView(button(if (expanded) "Ocultar detalhes" else "Ver detalhes") { expanded = !expanded; renderRec(box, rec) })
        for (j in 0 until best.getJSONArray("justification").length()) details.addView(text("· " + best.getJSONArray("justification").getString(j), R.dimen.sy_text_secondary, secondary = true))
        rec.optJSONObject("conservative")?.let { details.addView(text("Conservadora: ${it.getString("label")}", R.dimen.sy_text_secondary)) }
        val resp = rec.getJSONArray("opponent_responses")
        for (j in 0 until resp.length()) details.addView(text("Resposta provável: ${resp.getJSONObject(j).getString("label")}", R.dimen.sy_text_secondary, secondary = true))
        for (j in 1 until risks.length()) details.addView(text("Risco: ${risks.getString(j)}", R.dimen.sy_text_secondary).apply { setTextColor(col(R.color.sy_danger_text)) })
        val unk = conf.getJSONArray("unknowns")
        for (j in 0 until unk.length()) details.addView(text("Desconhecido: ${unk.getString(j)}", R.dimen.sy_text_secondary, secondary = true))
        details.addView(text(rec.optString("disclaimer"), R.dimen.sy_text_secondary, secondary = true))
        box.addView(details)
    }

    private fun finish(body: LinearLayout, result: String) {
        Engine.call("session.finish", JSONObject().put("result", result), onError = { act.toast(it) }) { lastRec = null; startView(body) }
    }

    private fun hpSeek(initial: Double, onChange: (Double) -> Unit) = SeekBar(act).apply {
        max = 100; progress = initial.toInt(); minimumHeight = act.dp(48)
        setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(s: SeekBar?, p: Int, u: Boolean) = onChange(p.toDouble())
            override fun onStartTrackingTouch(s: SeekBar?) {}
            override fun onStopTrackingTouch(s: SeekBar?) {}
        })
    }

    private fun slotOptions(slots: Int) = listOf<Int?>(null).plus((0 until slots).toList()).map { it to (if (it == null) "Reserva" else "Ativo ${it + 1}") }

    private fun editOpp(body: LinearLayout, opp: JSONArray, i: Int, slots: Int): Unit = with(act) {
        val o = opp.getJSONObject(i)
        val v = vbox()
        v.addView(autocomplete("Espécie", Data.species, o.optString("species")) { o.put("species", it) })
        v.addView(text("HP %", R.dimen.sy_text_secondary, secondary = true)); v.addView(hpSeek(o.optDouble("hp_pct", 100.0)) { o.put("hp_pct", it) })
        v.addView(spinner(slotOptions(slots), if (o.isNull("active_slot")) null else o.optInt("active_slot")) { o.put("active_slot", it ?: JSONObject.NULL) })
        val mv = o.optJSONArray("revealed_moves") ?: JSONArray()
        val moves = (0 until mv.length()).map { mv.getString(it) }.toMutableList()
        for (k in 0 until 4) v.addView(autocomplete("Golpe revelado ${k + 1}", Data.moveNames.toList(), moves.getOrNull(k) ?: "") { id -> while (moves.size <= k) moves.add(""); moves[k] = id })
        v.addView(autocomplete("Item revelado", Data.items, o.optString("item")) { o.put("item", it) })
        AlertDialog.Builder(this).setTitle("Adversário (somente revelado)").setView(android.widget.ScrollView(this).apply { addView(v) })
            .setPositiveButton("Salvar") { _, _ ->
                o.put("revealed_moves", JSONArray(moves.filter { it.isNotEmpty() }))
                if (o.optString("species").isEmpty()) opp.remove(i)
                update(body, JSONObject().put("opponent", opp))
            }
            .setNeutralButton("Remover") { _, _ -> opp.remove(i); update(body, JSONObject().put("opponent", opp)) }
            .setNegativeButton("Cancelar") { _, _ -> if (opp.getJSONObject(i).optString("species").isEmpty()) opp.remove(i) }.show()
        Unit
    }

    private fun editMine(body: LinearLayout, mine: JSONArray, i: Int, slots: Int): Unit = with(act) {
        val m = mine.getJSONObject(i)
        val v = vbox()
        v.addView(text("HP %", R.dimen.sy_text_secondary, secondary = true)); v.addView(hpSeek(m.optDouble("hp_pct", 100.0)) { m.put("hp_pct", it) })
        v.addView(spinner(slotOptions(slots), if (m.isNull("active_slot")) null else m.optInt("active_slot")) { m.put("active_slot", it ?: JSONObject.NULL) })
        AlertDialog.Builder(this).setView(v).setPositiveButton("Salvar") { _, _ ->
            if (!m.isNull("active_slot")) for (k in 0 until mine.length()) { val o = mine.getJSONObject(k); if (k != i && !o.isNull("active_slot") && o.getInt("active_slot") == m.getInt("active_slot")) o.put("active_slot", JSONObject.NULL) }
            update(body, JSONObject().put("mine", mine))
        }.setNegativeButton("Cancelar", null).show()
        Unit
    }
}
