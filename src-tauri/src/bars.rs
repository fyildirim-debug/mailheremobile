//! Sistem çubukları: durum ve gezinme çubuğu simgeleri uygulamanın temasını
//! izler. Pencere kenardan kenaradır (MainActivity.enableEdgeToEdge); tema
//! dosyası yalnız telefonun gece kipini bilir, kullanıcı uygulamada başka
//! tema seçmiş olabilir.
//!
//! Aynı çağrı açılış ekranını da ayarlar: Android'in açılış ekranı (ve ilk
//! pencere zemini) temadan, yani telefonun gece kipinden çizilir; uygulamada
//! seçilen temayı ve AMOLED siyah tercihini bilmez. Arayüz bunları yollar,
//! kabuk sonraki açılışlar için saklar (`AcilisTemasi.kt`); böylece açılışta
//! açık → koyu ya da koyu gri → siyah parlaması olmaz.

use mh_core::AppError;
use tauri::AppHandle;

type Res<T> = Result<T, AppError>;

/// Açılış ekranı seçimi (`AcilisTemasi.kt` ile aynı adlar): seçilen tema
/// (`system` | `light` | `dark`) ve AMOLED siyah tercihinden. AMOLED yalnız
/// koyu temada etkilidir. Tema yollanmadıysa (eski arayüz) ya da tanınmıyorsa
/// `None`: açılış ekranına dokunulmaz.
pub fn acilis(theme: Option<&str>, black: bool) -> Option<&'static str> {
    match (theme?, black) {
        ("system", false) => Some("sistem"),
        ("system", true) => Some("sistemSiyah"),
        ("light", _) => Some("acik"),
        ("dark", false) => Some("koyu"),
        ("dark", true) => Some("siyah"),
        _ => None,
    }
}

/// Koyu temada açık renk simgeler, açık temada koyu simgeler; `theme` ve
/// `black` verilirse sonraki açılışın açılış ekranı da buna göre çizilir.
#[tauri::command]
pub async fn system_bars(
    app: AppHandle,
    dark: bool,
    theme: Option<String>,
    black: Option<bool>,
) -> Res<()> {
    if !cfg!(target_os = "android") {
        return Ok(());
    }
    let acilis = acilis(theme.as_deref(), black.unwrap_or(false));
    // Eklenti çağrısı ana iş parçacığını beklemesin (`qr_scan` ile aynı).
    let res = tokio::task::spawn_blocking(move || {
        crate::plugin::call::<serde_json::Value>(
            &app,
            "systemBars",
            serde_json::json!({ "dark": dark, "acilis": acilis }),
        )
    })
    .await
    .map_err(mh_app::state::internal)?;
    // Yalnız simge rengidir; uygulanamazsa çalışma sürer, günlüğe yazılır.
    if let Err(e) = res {
        tracing::warn!(error = %e, "sistem çubukları ayarlanamadı");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acilis_secimi_temayi_ve_amoled_tercihini_izler() {
        // Telefonun temasını izleyen uygulama: açılış ekranı da izler.
        assert_eq!(acilis(Some("system"), false), Some("sistem"));
        // AMOLED yalnız koyu temada etkilidir: telefon koyu kipteyse siyah.
        assert_eq!(acilis(Some("system"), true), Some("sistemSiyah"));
        // Uygulamada sabit tema: telefon başka kipte olsa da açılış ona uyar.
        assert_eq!(acilis(Some("light"), false), Some("acik"));
        assert_eq!(acilis(Some("light"), true), Some("acik"));
        assert_eq!(acilis(Some("dark"), false), Some("koyu"));
        assert_eq!(acilis(Some("dark"), true), Some("siyah"));
        // Eski arayüz temayı yollamaz; bilinmeyen değerde açılışa dokunulmaz.
        assert_eq!(acilis(None, true), None);
        assert_eq!(acilis(Some("mor"), false), None);
        assert_eq!(acilis(Some(""), false), None);
    }
}
