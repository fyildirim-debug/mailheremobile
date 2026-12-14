package com.furkanyildirim.mailhere.plugin

import android.content.Intent
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject

/**
 * Etkinliğe gelen "yazma ekranını aç" niyetleri: başka uygulamadaki e-posta
 * bağlantısı (`ACTION_VIEW` / `ACTION_SENDTO`, `mailto:` şeması; manifestteki
 * niyet süzgeci) ve "Yeni posta" uygulama kısayolu ([EYLEM_YENI_POSTA];
 * `res/xml/kisayollar.xml` → `KisayolActivity`). Bağlantı niyeti dış
 * uygulamadan gelir, yani güvenilmez girdidir:
 * burada yalnız tanınır ve Rust'a aktarılacak olaya çevrilir; adres ve ekler
 * Rust'ta ayrıştırılır ve doğrulanır (`src/mailto.rs` ve ortak
 * `mh_app::mailto`, birim testli). Hiçbir yol istisna fırlatmaz; adres ve
 * içerik günlüğe yazılmaz.
 *
 * Olay `src/eylem.rs` `Eylem::Yaz` biçimindedir:
 * `{ tur: "yaz", adres?: "mailto:…", alicilar?: string[], bilgi?: string[],
 * gizli?: string[], konu?: string, metin?: string }`.
 */
object YazmaNiyeti {
    private const val TAG = "Mailhere"
    private const val SEMA = "mailto:"

    /**
     * "Yeni posta" kısayolunun eylemi (`res/xml/kisayollar.xml` ile aynı ad):
     * alıcısız, boş yazma ekranı. Veri taşımaz.
     */
    const val EYLEM_YENI_POSTA = "com.furkanyildirim.mailhere.YENI_POSTA"

    /** Adres eklerinden (`EXTRA_EMAIL` / `_CC` / `_BCC`) alınan en çok adres ve tek adresin en çok uzunluğu. */
    private const val EN_COK_EK = 20
    private const val EK_EN_UZUN = 512

    /**
     * `EXTRA_SUBJECT` ve `EXTRA_TEXT` bu uzunlukta kesilir (Rust ayrıca
     * temizler ve 255 / 8000 karaktere indirir); dev bir ek köprüden geçmez.
     */
    private const val KONU_EN_UZUN = 1_000
    private const val METIN_EN_UZUN = 20_000

    /**
     * Niyet eski: geri yüklenen etkinliğin niyeti
     * ([com.furkanyildirim.mailhere.MainActivity]) ya da süreç yeniden
     * başlatılırken ([com.furkanyildirim.mailhere.YenidenBaslatActivity])
     * özgün niyetin "son uygulamalardan açıldı" bilgisi (yeniden başlatma
     * niyetin bayraklarını korumaz). Eski niyet yazma ekranı açmaz.
     */
    const val E_GECMISTEN = "mh.gecmisten"

    /**
     * Niyet yazma ekranı istiyorsa Rust'a gidecek olay; değilse `null`.
     * Son uygulamalardan yeniden açılan ya da geri yüklenen görevde eski
     * niyet yok sayılır: aynı bağlantı ikinci kez yazma ekranı açmaz.
     */
    fun olay(intent: Intent?): JSONObject? {
        if (intent == null) return null
        return try {
            if (gecmisten(intent)) return null
            when (intent.action) {
                EYLEM_YENI_POSTA -> JSONObject().put("tur", "yaz")
                Intent.ACTION_VIEW, Intent.ACTION_SENDTO -> postaBaglantisi(intent)
                else -> null
            }
        } catch (e: Exception) {
            // Bozuk ek (çözülemeyen Parcelable vb.): niyet yok sayılır.
            Log.w(TAG, "yazma niyeti okunamadı: ${e.javaClass.simpleName}")
            null
        }
    }

    private fun gecmisten(intent: Intent): Boolean =
        intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY != 0 ||
            intent.getBooleanExtra(E_GECMISTEN, false)

    /** `mailto:` adresi ve (varsa) niyetin adres, konu ve metin ekleri; başka şema `null`. */
    private fun postaBaglantisi(intent: Intent): JSONObject? {
        val adres = intent.dataString ?: return null
        if (!adres.startsWith(SEMA, ignoreCase = true)) return null
        val olay = JSONObject().put("tur", "yaz").put("adres", adres)
        adresEki(intent, Intent.EXTRA_EMAIL)?.let { olay.put("alicilar", it) }
        adresEki(intent, Intent.EXTRA_CC)?.let { olay.put("bilgi", it) }
        adresEki(intent, Intent.EXTRA_BCC)?.let { olay.put("gizli", it) }
        metinEki(intent, Intent.EXTRA_SUBJECT, KONU_EN_UZUN)?.let { olay.put("konu", it) }
        metinEki(intent, Intent.EXTRA_TEXT, METIN_EN_UZUN)?.let { olay.put("metin", it) }
        return olay
    }

    /** Adres dizisi eki: en çok [EN_COK_EK] adres, aşırı uzun olanlar atılır; yoksa `null`. */
    private fun adresEki(intent: Intent, ad: String): JSONArray? {
        val ek = intent.getStringArrayExtra(ad)
        if (ek.isNullOrEmpty()) return null
        val out = JSONArray()
        for (a in ek.filterNotNull().take(EN_COK_EK)) {
            if (a.length <= EK_EN_UZUN) out.put(a)
        }
        return if (out.length() > 0) out else null
    }

    /** Metin eki (düz metin; biçimli metnin yalnız yazısı), [enUzun] karakterde kesilir; boşsa `null`. */
    private fun metinEki(intent: Intent, ad: String, enUzun: Int): String? {
        val metin = intent.getCharSequenceExtra(ad)?.toString() ?: return null
        return metin.take(enUzun).ifBlank { null }
    }
}
