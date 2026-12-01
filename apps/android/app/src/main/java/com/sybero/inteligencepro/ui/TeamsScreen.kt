// Times (mobile): lista virtualizada, editor compacto, avaliação, legalidade e Team Builder.
// Desenvolvido por Marcelo de Oliveira Lima
package com.sybero.inteligencepro.ui

import android.view.View
import android.view.ViewGroup
import android.widget.LinearLayout
import android.widget.TextView
import androidx.recyclerview.widget.LinearLayoutManager
import androidx.recyclerview.widget.RecyclerView
import com.sybero.inteligencepro.R
import com.sybero.inteligencepro.core.Engine
import org.json.JSONArray
import org.json.JSONObject

/** Adapter genérico de lista virtualizada (linhas título/subtítulo). */
class RowAdapter(private val rows: List<Pair<String, String>>, private val onClick: (Int) -> Unit) : RecyclerView.Adapter<RowAdapter.VH>() {
    class VH(v: View) : RecyclerView.ViewHolder(v) { val t: TextView = v.findViewById(R.id.row_title); val s: TextView = v.findViewById(R.id.row_sub) }
    override fun onCreateViewHolder(p: ViewGroup, type: Int) = VH(android.view.LayoutInflater.from(p.context).inflate(R.layout.item_row, p, false))
    override fun getItemCount() = rows.size
    override fun onBindViewHolder(h: VH, i: Int) { h.t.text = rows[i].first; h.s.text = rows[i].second; h.itemView.setOnClickListener { onClick(h.bindingAdapterPosition) } }
}

fun MainActivity.list(rows: List<Pair<String, String>>, onClick: (Int) -> Unit) = RecyclerView(this).apply {
    layoutManager = LinearLayoutManager(context); adapter = RowAdapter(rows, onClick); isNestedScrollingEnabled = false
    layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
}

class TeamsScreen(act: MainActivity) : Screen(act) {
    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title("Times"))
        root.addView(hbox().apply {
            addView(button("Novo time", primary = true) { push(TeamEditScreen(act, null)) })
            addView(button("Team Builder") { push(BuilderScreen(act)) })
        })
        val holder = vbox(0); root.addView(holder)
        Engine.call("team.list") { t ->
            val arr = t as JSONArray
            if (arr.length() == 0) { holder.addView(text("Nenhum time salvo.", secondary = true)); return@call }
            val items = (0 until arr.length()).map { arr.getJSONObject(it) }
            holder.addView(list(items.map { it.getString("name") to "${it.getString("format")} · v${it.getInt("version")} · ${it.getJSONArray("members").length()} Pokémon" }) { i -> push(TeamEditScreen(act, items[i])) })
        }
        scroll(root)
    }
}

/** Editor compacto de set (reutilizado por Times, Inventário e Calculadora). */
fun MainActivity.setEditor(set: JSONObject): LinearLayout {
    val v = vbox(0)
    val abilityHolder = vbox(0)
    fun abilities() {
        abilityHolder.removeAllViews()
        val ab = Data.speciesAbilities[set.optString("species")] ?: emptyList()
        if (ab.isNotEmpty() && set.optString("ability") !in ab) set.put("ability", ab.first())
        abilityHolder.addView(spinner(ab.map { it to (Data.abilityNames[it] ?: it) }, set.optString("ability")) { set.put("ability", it) })
    }
    v.addView(autocomplete("Espécie", Data.species, set.optString("species")) { set.put("species", it); abilities() })
    v.addView(abilityHolder); abilities()
    v.addView(autocomplete("Item", Data.items, set.optString("item")) { set.put("item", it) })
    v.addView(spinner(Data.natures, set.optString("nature", "serious")) { set.put("nature", it) })
    val sp = set.optJSONObject("sp") ?: JSONObject().also { set.put("sp", it) }
    v.addView(text("Stat Points (máx. 32 por atributo, 66 no total)", R.dimen.sy_text_secondary, secondary = true))
    val row = hbox()
    for (k in listOf("hp", "atk", "def", "spa", "spd", "spe")) row.addView(input(k.uppercase(), sp.optInt(k).toString(), number = true).apply {
        layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        addTextChangedListener(object : android.text.TextWatcher { override fun afterTextChanged(e: android.text.Editable?) { sp.put(k, e.toString().toIntOrNull() ?: 0) }
            override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}; override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {} })
    })
    v.addView(row)
    val mv = set.optJSONArray("moves") ?: JSONArray().also { set.put("moves", it) }
    for (k in 0 until 4) v.addView(autocomplete("Golpe ${k + 1}", Data.moveNames.toList(), mv.optString(k, "")) { id -> while (mv.length() <= k) mv.put(""); mv.put(k, id) })
    return v
}

fun cleanSet(s: JSONObject): JSONObject {
    val mv = s.optJSONArray("moves") ?: JSONArray()
    s.put("moves", JSONArray((0 until mv.length()).map { mv.getString(it) }.filter { it.isNotEmpty() }))
    if (s.optString("item").isEmpty()) s.put("item", JSONObject.NULL)
    if (!s.has("nature")) s.put("nature", "serious")
    return s
}

class TeamEditScreen(act: MainActivity, private val team: JSONObject?) : Screen(act) {
    private val members: JSONArray = team?.getJSONArray("members") ?: JSONArray()
    private var name = team?.optString("name") ?: "Novo time"
    private var format = team?.optString("format") ?: "doubles"

    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(input("Nome", name).apply { addTextChangedListener(object : android.text.TextWatcher { override fun afterTextChanged(e: android.text.Editable?) { name = e.toString() }
            override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}; override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {} }) })
        root.addView(spinner(listOf("singles" to "Singles", "doubles" to "Doubles"), format) { format = it })
        for (i in 0 until members.length()) {
            val m = members.getJSONObject(i)
            root.addView(panel().apply {
                addView(text(Data.speciesName(m.optString("species")), bold = true))
                addView(text(m.optJSONArray("moves")?.let { a -> (0 until a.length()).joinToString(", ") { Data.moveName(a.getString(it)) } } ?: "", R.dimen.sy_text_secondary, secondary = true))
                addView(hbox().apply {
                    addView(button("Editar") { edit(i) })
                    addView(button("Remover") { members.remove(i); refresh() })
                })
            })
        }
        if (members.length() < 6) root.addView(button("+ Integrante") { members.put(JSONObject().put("species", "").put("moves", JSONArray()).put("sp", JSONObject())); edit(members.length() - 1) })
        val result = vbox(0)
        root.addView(hbox().apply {
            addView(button("Salvar", primary = true) {
                Engine.call("team.save", JSONObject().put("id", team?.optString("id") ?: JSONObject.NULL).put("name", name).put("format", format).put("members", members), onError = { toast(it) }) { toast("Time salvo"); select(2) }
            })
            addView(button("Avaliar") { evaluate(result) })
        })
        root.addView(result)
        scroll(root)
    }

    private fun edit(i: Int): Unit = with(act) {
        val s = members.getJSONObject(i)
        android.app.AlertDialog.Builder(this).setView(android.widget.ScrollView(this).apply { addView(vbox().apply { addView(setEditor(s)) }) })
            .setPositiveButton("OK") { _, _ -> cleanSet(s); if (s.optString("species").isEmpty()) members.remove(i); refresh() }
            .setNegativeButton("Cancelar") { _, _ -> if (s.optString("species").isEmpty()) { members.remove(i); refresh() } }.show()
        Unit
    }

    private fun evaluate(box: LinearLayout): Unit = with(act) {
        box.removeAllViews()
        val p = JSONObject().put("format", format).put("members", members)
        Engine.call("team.validate", p) { iss ->
            val a = iss as JSONArray
            for (k in 0 until a.length()) box.addView(text("• " + a.getJSONObject(k).getString("message"), R.dimen.sy_text_secondary).apply { setTextColor(col(R.color.sy_danger_text)) })
            Engine.call("team.evaluate", p, heavy = true, onError = { toast(it) }) { sc -> box.addView(scorePanel(sc as JSONObject)) }
        }
    }
}

fun MainActivity.scorePanel(sc: JSONObject): View = panel().apply {
    addView(text("${sc.getInt("total")} · ${sc.getString("grade")}", R.dimen.sy_text_title, bold = true, mono = true))
    val d = sc.getJSONArray("dimensions")
    for (k in 0 until d.length()) { val x = d.getJSONObject(k)
        addView(text("${x.getString("name")}: ${x.getDouble("score").toInt()}", R.dimen.sy_text_secondary)); addView(meter(x.getDouble("score") / 100))
        addView(text(x.getString("rationale"), R.dimen.sy_text_secondary, secondary = true)) }
    val l = sc.getJSONArray("limitations")
    for (k in 0 until l.length()) addView(text("Limitação: ${l.getString(k)}", R.dimen.sy_text_secondary, secondary = true))
}

class BuilderScreen(act: MainActivity) : Screen(act) {
    override fun build(): View = with(act) {
        val root = vbox()
        root.addView(title("Team Builder"))
        var format = "doubles"; var mode = "balanced"; var arch = ""
        root.addView(spinner(listOf("singles" to "Singles", "doubles" to "Doubles"), format) { format = it })
        root.addView(spinner(listOf("balanced" to "Equilibrado", "meta" to "Melhor do meta", "inventory" to "Meu inventário", "acquire" to "Com aquisições"), mode) { mode = it })
        root.addView(spinner(listOf("" to "Arquétipo livre", "balance" to "Balance", "hyper_offense" to "Hyper Offense", "bulky_offense" to "Bulky Offense", "stall" to "Stall",
            "rain" to "Rain", "sun" to "Sun", "sand" to "Sand", "trick_room" to "Trick Room", "anti_meta" to "Anti-Meta", "hybrid" to "Híbrido"), arch) { arch = it })
        val required = input("Obrigatórios (ids, vírgula)")
        root.addView(required)
        val status = text("", R.dimen.sy_text_secondary, secondary = true)
        val out = vbox(0)
        root.addView(button("Gerar", primary = true) {
            status.text = "Construindo… (busca limitada no perfil ${Data.profile})"; out.removeAllViews()
            val req = JSONObject().put("mode", mode).put("archetype", if (arch.isEmpty()) JSONObject.NULL else arch).put("results", 2)
                .put("beam_width", if (Data.profile == "performance") 6 else 3).put("seed", System.currentTimeMillis() % 100000)
                .put("required", JSONArray(required.text.split(",").map { it.trim() }.filter { it.isNotEmpty() }))
            Engine.call("team.build", JSONObject().put("format", format).put("request", req), heavy = true, onError = { status.text = it }) { r ->
                status.text = ""
                val arr = r as JSONArray
                for (k in 0 until arr.length()) { val t = arr.getJSONObject(k); val mem = t.getJSONArray("members")
                    out.addView(panel().apply {
                        addView(text("Composição ${k + 1}", bold = true))
                        for (j in 0 until mem.length()) addView(text("${Data.speciesName(mem.getJSONObject(j).getString("species"))} — ${t.getJSONArray("roles").getString(j)}", R.dimen.sy_text_secondary))
                        addView(text("Leads: ${(0 until t.getJSONArray("leads").length()).joinToString(" + ") { t.getJSONArray("leads").getString(it) }}", R.dimen.sy_text_secondary, secondary = true))
                        addView(scorePanel(t.getJSONObject("score")))
                        addView(button("Salvar time") { Engine.call("team.save", JSONObject().put("name", "Builder ${t.getJSONObject("score").getInt("total")}").put("format", format).put("members", mem)) { toast("Salvo") } })
                    }) }
            }
        })
        root.addView(status); root.addView(out)
        scroll(root)
    }
}
