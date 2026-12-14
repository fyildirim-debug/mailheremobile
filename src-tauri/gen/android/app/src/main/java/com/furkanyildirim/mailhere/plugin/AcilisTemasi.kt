package com.furkanyildirim.mailhere.plugin

import android.app.Activity
import android.content.Context
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.util.Log
import androidx.core.content.ContextCompat
import com.furkanyildirim.mailhere.R

/**
 * Açılış ekranı ve pencere zemini, uygulamada seçilen temaya göre.
 *
 * Android açılış ekranını (ve etkinliğin ilk pencere zeminini) temadan,
 * yani telefonun gece kipinden çizer; uygulamada seçilen temayı (açık / koyu)
 * ve yalnız arayüzde tutulan AMOLED siyah tercihini bilmez. Telefon açık
 * kipteyken koyu temalı uygulama açık zeminle, AMOLED siyah seçiliyken koyu
 * gri zeminle açılıp arayüz gelince renk değiştirirdi (parlama).
 *
 * Arayüz seçimi her tema değişiminde yollar (`system_bars` → [sec]); seçim
 * burada saklanır ve:
 * - Android 12+: sistemin sonraki açılışlarda kullanacağı açılış teması
 *   değiştirilir (`SplashScreen.setSplashScreenTheme`; sistem saklar),
 * - her sürümde: etkinlik açılırken pencere zemini seçilen renge çekilir
 *   ([zeminiUygula]).
 *
 * Android 11 ve öncesinde ilk pencere temadan çizilir ve değiştirilemez;
 * orada yalnız pencere zemini düzelir. Seçim adları `src/bars.rs` `acilis`
 * ile aynıdır. Gizli veri değildir; yalnız görünüm tercihi saklanır.
 */
object AcilisTemasi {
    private const val TAG = "Mailhere"
    private const val TERCIH = "mailhere-gorunum"
    private const val ANAHTAR = "acilis"

    /** Telefonun temasını izle (varsayılan; açılış temasına dokunulmaz). */
    const val SISTEM = "sistem"
    /** Telefonu izle; koyu kipte tam siyah. */
    const val SISTEM_SIYAH = "sistemSiyah"
    const val ACIK = "acik"
    const val KOYU = "koyu"
    const val SIYAH = "siyah"

    private val SECIMLER = setOf(SISTEM, SISTEM_SIYAH, ACIK, KOYU, SIYAH)

    private fun tercih(ctx: Context) =
        ctx.applicationContext.getSharedPreferences(TERCIH, Context.MODE_PRIVATE)

    /** Saklı seçim; yoksa ya da tanınmıyorsa [SISTEM]. */
    fun kayitli(ctx: Context): String =
        try {
            tercih(ctx).getString(ANAHTAR, SISTEM)?.takeIf { it in SECIMLER } ?: SISTEM
        } catch (e: Exception) {
            SISTEM
        }

    /**
     * Seçimi saklar, pencere zeminini hemen uygular ve (Android 12+) sonraki
     * açılışların açılış temasını değiştirir. Ana iş parçacığında çağrılır.
     * Tanınmayan seçim yok sayılır; hiçbir yol istisna fırlatmaz.
     */
    fun sec(activity: Activity, secim: String) {
        if (secim !in SECIMLER) return
        try {
            val degisti = kayitli(activity) != secim
            if (degisti) tercih(activity).edit().putString(ANAHTAR, secim).apply()
            zeminiUygula(activity, secim)
            // Sistem seçimi kendisi saklar; yine de her çağrıda yazılır ki
            // uygulama verisi silinmeden kalan eski seçim düzelsin.
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                activity.splashScreen.setSplashScreenTheme(tema(secim))
            }
        } catch (e: Exception) {
            Log.w(TAG, "açılış teması uygulanamadı: ${e.javaClass.simpleName}")
        }
    }

    /** Pencere zeminini saklı (ya da verilen) seçimin rengine çeker. */
    fun zeminiUygula(activity: Activity, secim: String = kayitli(activity)) {
        try {
            val renk = ContextCompat.getColor(activity, renk(secim))
            activity.window.setBackgroundDrawable(ColorDrawable(renk))
        } catch (e: Exception) {
            Log.w(TAG, "pencere zemini uygulanamadı: ${e.javaClass.simpleName}")
        }
    }

    /** Açılış teması; [SISTEM] için 0: manifestteki temaya (telefonu izler) dönülür. */
    private fun tema(secim: String): Int = when (secim) {
        ACIK -> R.style.Theme_Mailhere_AcilisAcik
        KOYU -> R.style.Theme_Mailhere_AcilisKoyu
        SIYAH -> R.style.Theme_Mailhere_AcilisSiyah
        SISTEM_SIYAH -> R.style.Theme_Mailhere_AcilisSistemSiyah
        else -> 0
    }

    /** Zemin rengi; sistem seçimlerinde kaynak gece kipine göre çözülür. */
    private fun renk(secim: String): Int = when (secim) {
        ACIK -> R.color.acilis_acik
        KOYU -> R.color.acilis_koyu
        SIYAH -> R.color.acilis_siyah
        SISTEM_SIYAH -> R.color.acilis_sistem_siyah
        else -> R.color.zemin
    }
}
