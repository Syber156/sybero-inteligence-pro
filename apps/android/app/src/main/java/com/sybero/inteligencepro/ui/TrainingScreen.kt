// Treinamento (mobile): revisão de partidas, cenários por turno e evolução pessoal.
// Desenvolvido por Marcelo de Oliveira Lima
package com.sybero.inteligencepro.ui

import android.app.AlertDialog
import android.view.View
import com.sybero.inteligencepro.R
import com.sybero.inteligencepro.core.Engine
import org.json.JSONArray
import org.json.JSONObject

/** Diálogo de escolha estruturada por slot ativo (usado em Batalha e Treinamento). */
fun MainActivity.pickChoices(s: JSONObject, title: String, onDone: (JSONArray, String) -> Unit) {
    val sets = s.getJSONObject("team").getJSONArray("sets")
    val mine = s.getJSONArray("mine")
    val doubles = s.optString("format") == "doubles"
    val opp = s.getJSONArray("opponent")
    val active = (0 until mine.length()).map { mine.getJSONObject(it) }.filter { !it.isNull("active_slot") && it.optDouble("hp_pct", 100.0) > 0 }.sortedBy { it.getInt("active_slot") }
    val bench = (0 until mine.length()).map { mine.getJSONObject(it) }.filter { it.isNull("active_slot") && it.optBoolean("brought", true) && it.optDouble("hp_pct", 100.0) > 0 }
    if (active.isEmpty()) { toast("Nenhum Pokémon ativo informado"); return }
    val v = vbox()
    val choices = active.map { a ->
        val set = sets.getJSONObject(a.getInt("index"))
        val mv = set.getJSONArray("moves")
        JSONObject().put("slot", a.getInt("active_slot")).put("kind", "move").put("move_id", mv.getString(0)).put("mega", false)
    }
    active.forEachIndexed { k, a ->
        val set = sets.getJSONObject(a.getInt("index"))
        val mv = set.getJSONArray("moves")
        val c = choices[k]
        val opts = (0 until mv.length()).map { "move:" + mv.getString(it) to Data.moveName(mv.getString(it)) } +
            bench.map { b -> sets.getJSONObject(b.getInt("index")).getString("species").let { "switch:$it" to "Trocar por ${Data.speciesName(it)}" } }
        v.addView(text("${Data.speciesName(set.getString("species"))} (ativo ${a.getInt("active_slot") + 1})", bold = true))
        v.addView(spinner(opts, opts.first().first) { key ->
            val (kind, id) = key.split(":", limit = 2)
            if (kind == "switch") { c.put("kind", "switch").put("switch_species", id).remove("move_id") } else { c.put("kind", "move").put("move_id", id).remove("switch_species") }
        })
        if (doubles) {
            val targets = listOf<Pair<String, String>>("auto" to "Alvo automático") + (0 until opp.length()).map { opp.getJSONObject(it) }.filter { !it.isNull("active_slot") }
                .map { "1:${it.getInt("active_slot")}" to Data.speciesName(it.getString("species")) }
            v.addView(spinner(targets, "auto") { t -> if (t == "auto") c.remove("target") else c.put("target", JSONArray(t.split(":").map { it.toInt() })) })
        }
    }
    val oppIn = input("Ações adversárias observadas")
    v.addView(oppIn)
    AlertDialog.Builder(this).setTitle(title).setView(android.widget.ScrollView(this).apply { addView(v) })
        .setPositiveButton("Salvar") { _, _ -> onDone(JSONArray(choices), oppIn.text.toString().trim()) }
        .setNegativeButton("Cancelar", null).show()
}

fun choicesLabel(s: JSONObject, choices: JSONArray): String {
    val sets = s.getJSONObject("team").getJSONArray("sets"); val mine = s.getJSONArray("mine")
    return (0 until choices.length()).joinToString(" + ") { i ->
        val c = choices.getJSONObject(i)
        val m = (0 until mine.length()).map { mine.getJSONObject(it) }.firstOrNull { !it.isNull("active_slot") && it.getInt("active_slot") == c.getInt("slot") }
        val who = m?.let { Data.speciesName(sets.getJSONObject(it.getInt("index")).getString("species")) } ?: "Slot ${c.getInt("slot") + 1}"
        if (c.getString("kind") == "switch") "$who: trocar por ${Data.speciesName(c.getString("switch_species"))}" else "$who: ${Data.moveName(c.getString("move_id"))}"
    }
}

class TrainingScreen(act: MainActivity) : Screen(act) {
    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title("Treinamento"))
        val stats = vbox(0); root.addView(stats)
        Engine.call("history.personal") { r -> val p = r as JSONObject
            stats.addView(panel().apply {
                addView(text("Vitórias: ${p.getJSONObject("total").getInt("wins")}/${p.getJSONObject("total").getInt("games")}", bold = true))
                val ins = p.getJSONArray("insights"); for (i in 0 until ins.length()) addView(text("• " + ins.getString(i), R.dimen.sy_text_secondary))
                addView(text(p.getString("note"), R.dimen.sy_text_secondary, secondary = true))
            })
        }
        val holder = vbox(0); root.addView(holder)
        Engine.call("history.list", JSONObject().put("limit", 50)) { r -> val a = r as JSONArray
            val items = (0 until a.length()).map { a.getJSONObject(it) }.filter { !it.isNull("session_id") }
            if (items.isEmpty()) { holder.addView(text("Finalize partidas registrando os turnos para revisá-las.", secondary = true)); return@call }
            holder.addView(list(items.map { (if (it.getString("result") == "win") "Vitória" else "Derrota") + " · " + it.getString("format") to "Toque para revisar" }) { i -> push(ReviewScreen(act, items[i].getString("session_id"))) })
        }
        scroll(root)
    }
}

class ReviewScreen(act: MainActivity, private val sessionId: String) : Screen(act) {
    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title("Revisão"))
        val status = text("Revisando decisões…", R.dimen.sy_text_secondary, secondary = true); root.addView(status)
        val box = vbox(0); root.addView(box)
        Engine.call("replay.review", JSONObject().put("session_id", sessionId).put("profile", Data.profile), heavy = true, onError = { status.text = it }) { r ->
            val rv = r as JSONObject
            status.text = "Críticas: ${rv.getJSONArray("critical_turns").length()} · arrependimento médio ${if (rv.isNull("avg_regret")) "—" else "%.3f".format(rv.getDouble("avg_regret"))}"
            rv.optJSONObject("leads")?.let { l -> box.addView(text("Leads: ${l.getJSONArray("chosen").join(" + ").replace("\"", "")} · sugeridos ${l.getJSONArray("suggested").join(" + ").replace("\"", "")}", R.dimen.sy_text_secondary)) }
            val t = rv.getJSONArray("turns")
            for (i in 0 until t.length()) { val x = t.getJSONObject(i)
                box.addView(panel(accent = x.optBoolean("critical")).apply {
                    addView(text("Turno ${x.getInt("turn")} · ${x.getString("kind")}" + if (x.isNull("rank")) "" else " · ${x.getInt("rank")}º de ${x.getInt("candidates")}", bold = true))
                    addView(text("Realizada: ${x.optString("chosen", "—")}", R.dimen.sy_text_secondary))
                    addView(text("Melhor estimada: ${x.getString("best")}", R.dimen.sy_text_secondary))
                    if (!x.isNull("regret")) { addView(meter(x.getDouble("regret") * 5)); addView(text("Arrependimento %.3f (heurístico)".format(x.getDouble("regret")), R.dimen.sy_text_secondary, secondary = true)) }
                    addView(button("Treinar este turno") { train(x.getInt("turn")) })
                })
            }
            val w = rv.getJSONArray("win_conditions"); for (i in 0 until w.length()) box.addView(text("• " + w.getString(i), R.dimen.sy_text_secondary))
            box.addView(text(rv.getString("disclaimer"), R.dimen.sy_text_secondary, secondary = true))
        }
        scroll(root)
    }

    private fun train(turn: Int): Unit = with(act) {
        Engine.call("replay.turns", JSONObject().put("session_id", sessionId)) { r ->
            val a = r as JSONArray
            val snap = (0 until a.length()).map { a.getJSONObject(it) }.firstOrNull { it.getInt("turn") == turn } ?: return@call
            pickChoices(snap.getJSONObject("situation"), "Qual seria sua jogada?") { choices, _ ->
                Engine.call("training.grade", JSONObject().put("session_id", sessionId).put("turn", turn).put("choices", choices), heavy = true, onError = { toast(it) }) { g ->
                    val x = g as JSONObject
                    val msg = if (x.isNull("rank")) "Jogada não avaliada" else "Sua jogada: ${x.getInt("rank")}º de ${x.getInt("candidates")} · arrependimento %.3f\nMelhor estimada: %s".format(x.getDouble("regret"), x.getString("best"))
                    AlertDialog.Builder(this).setMessage(msg).setPositiveButton("OK", null).show()
                }
            }
        }
    }
}
