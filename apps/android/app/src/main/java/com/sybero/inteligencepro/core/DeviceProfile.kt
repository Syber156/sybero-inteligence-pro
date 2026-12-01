// Detecção de capacidade do aparelho e perfis Ultra Lite / Balanced / Performance.
// Desenvolvido por Marcelo de Oliveira Lima
package com.sybero.inteligencepro.core

import android.app.ActivityManager
import android.content.Context
import android.os.BatteryManager
import android.os.Build
import android.os.PowerManager

object DeviceProfile {
    data class Snapshot(val totalRamMb: Long, val availRamMb: Long, val lowRam: Boolean, val cores: Int, val batteryPct: Int, val charging: Boolean, val thermal: Int, val powerSave: Boolean)

    fun snapshot(ctx: Context): Snapshot {
        val am = ctx.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        val mi = ActivityManager.MemoryInfo().also { am.getMemoryInfo(it) }
        val bm = ctx.getSystemService(Context.BATTERY_SERVICE) as BatteryManager
        val pm = ctx.getSystemService(Context.POWER_SERVICE) as PowerManager
        val thermal = if (Build.VERSION.SDK_INT >= 29) pm.currentThermalStatus else 0
        return Snapshot(mi.totalMem / 1_048_576, mi.availMem / 1_048_576, am.isLowRamDevice || mi.lowMemory, Runtime.getRuntime().availableProcessors(),
            bm.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY), bm.isCharging, thermal, pm.isPowerSaveMode)
    }

    /** Perfil recomendado. Reduz profundidade da busca, nunca altera fórmulas ou regras. */
    fun recommended(s: Snapshot): String = when {
        s.lowRam || s.totalRamMb < 3000 || s.cores <= 4 -> "ultra_lite"
        s.powerSave || s.thermal >= 3 || (s.batteryPct in 0..15 && !s.charging) -> "ultra_lite"
        s.totalRamMb >= 6000 && s.cores >= 8 && s.thermal < 2 -> "performance"
        else -> "balanced"
    }

    /** Ajuste dinâmico: rebaixa o perfil sob calor, bateria baixa ou pouca memória. */
    fun effective(chosen: String, s: Snapshot): String =
        if (s.thermal >= 3 || s.availRamMb < 200 || s.powerSave) "ultra_lite"
        else if (chosen == "performance" && (s.thermal >= 2 || s.availRamMb < 600)) "balanced" else chosen
}
