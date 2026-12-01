// Utilitários de UI nativa (Views) seguindo o Design System. Desenvolvido por Marcelo de Oliveira Lima
package com.sybero.inteligencepro.ui

import android.content.Context
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.text.InputType
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.*
import com.sybero.inteligencepro.R

fun Context.dp(v: Int): Int = (v * resources.displayMetrics.density).toInt()
fun Context.col(id: Int): Int = getColor(id)

fun Context.vbox(pad: Int = 16): LinearLayout = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(dp(pad), dp(pad), dp(pad), dp(pad)) }
fun Context.hbox(): LinearLayout = LinearLayout(this).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }

fun Context.text(s: CharSequence, size: Int = R.dimen.sy_text_body, secondary: Boolean = false, bold: Boolean = false, mono: Boolean = false): TextView = TextView(this).apply {
    text = s
    setTextSize(TypedValue.COMPLEX_UNIT_PX, resources.getDimension(size))
    setTextColor(col(if (secondary) R.color.sy_text_secondary else R.color.sy_text_primary))
    if (bold) setTypeface(typeface, Typeface.BOLD)
    if (mono) typeface = Typeface.MONOSPACE
}

fun Context.title(s: String) = text(s, R.dimen.sy_text_title, bold = true).apply { setPadding(0, 0, 0, dp(8)) }
fun Context.section(s: String) = text(s, R.dimen.sy_text_subtitle, bold = true).apply { setPadding(0, dp(12), 0, dp(4)) }

/** Painel com borda de 1dp, raio 8dp, superfície. */
fun Context.panel(accent: Boolean = false): LinearLayout = vbox(12).apply {
    background = GradientDrawable().apply {
        setColor(col(R.color.sy_surface)); cornerRadius = dp(8).toFloat()
        setStroke(dp(1), col(if (accent) R.color.sy_primary else R.color.sy_border))
    }
    layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(12) }
}

fun Context.button(label: String, primary: Boolean = false, onClick: () -> Unit): Button = Button(this).apply {
    text = label; isAllCaps = false; minHeight = dp(48); minimumHeight = dp(48)
    setTextColor(col(if (primary) R.color.sy_on_primary else R.color.sy_text_primary))
    background = GradientDrawable().apply {
        setColor(col(if (primary) R.color.sy_primary else R.color.sy_surface)); cornerRadius = dp(6).toFloat()
        if (!primary) setStroke(dp(1), col(R.color.sy_border))
    }
    stateListAnimator = null
    setOnClickListener { onClick() }
    layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { marginEnd = dp(8); topMargin = dp(4) }
}

fun Context.input(hint: String, value: String = "", number: Boolean = false): EditText = EditText(this).apply {
    this.hint = hint; setText(value); minHeight = dp(48); setSingleLine()
    setTextColor(col(R.color.sy_text_primary)); setHintTextColor(col(R.color.sy_text_secondary))
    if (number) inputType = InputType.TYPE_CLASS_NUMBER
}

/** Campo com autocompletar sobre pares (id, nome). Retorna o id selecionado via callback. */
fun Context.autocomplete(hint: String, options: List<Pair<String, String>>, initial: String = "", onPick: (String) -> Unit): AutoCompleteTextView =
    AutoCompleteTextView(this).apply {
        this.hint = hint; minHeight = dp(48); threshold = 1; setSingleLine()
        setTextColor(col(R.color.sy_text_primary)); setHintTextColor(col(R.color.sy_text_secondary))
        setText(options.firstOrNull { it.first == initial }?.second ?: initial)
        setAdapter(ArrayAdapter(context, android.R.layout.simple_dropdown_item_1line, options.map { it.second }))
        setOnItemClickListener { parent, _, pos, _ ->
            val name = parent.getItemAtPosition(pos) as String
            options.firstOrNull { it.second == name }?.let { onPick(it.first) }
        }
    }

fun <T> Context.spinner(items: List<Pair<T, String>>, selected: T?, onPick: (T) -> Unit): Spinner = Spinner(this).apply {
    adapter = ArrayAdapter(context, android.R.layout.simple_spinner_dropdown_item, items.map { it.second })
    minimumHeight = dp(48)
    items.indexOfFirst { it.first == selected }.takeIf { it >= 0 }?.let { setSelection(it) }
    onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
        override fun onItemSelected(p: AdapterView<*>?, v: View?, pos: Int, id: Long) = onPick(items[pos].first)
        override fun onNothingSelected(p: AdapterView<*>?) {}
    }
}

fun Context.meter(value: Double): ProgressBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
    max = 100; progress = (value.coerceIn(0.0, 1.0) * 100).toInt()
    layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, dp(6))
}

fun Context.banner(msg: String, danger: Boolean = false): TextView = text(msg, R.dimen.sy_text_secondary).apply {
    setPadding(dp(12), dp(8), dp(12), dp(8))
    background = GradientDrawable().apply { setColor(col(R.color.sy_surface)); cornerRadius = dp(6).toFloat(); setStroke(dp(1), col(if (danger) R.color.sy_danger else R.color.sy_warning)) }
    layoutParams = LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(12) }
}
