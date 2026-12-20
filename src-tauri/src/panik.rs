//! Panik politikası (sürüm profili `panic = "unwind"`).
//!
//! Çekirdek güvenilmez girdi işler (posta ayrıştırma, HTML temizleme). Oradaki
//! bir hata `panic = "abort"` altında süreci sonlandırıyordu; aynı posta her
//! işlendiğinde uygulama yeniden kapanıyordu (0.12.0, bağlantı metninde `&`
//! ve Türkçe harf). Profil `unwind`e alındı; panik artık yalnız kendi işini
//! düşürür. Ama her iş parçacığında değil:
//!
//! - **Çalışma ortamlarının iş parçacıkları** ([`ORTAM`] ve etkinliksiz
//!   çekirdeğin [`mh_app::headless::RUNTIME_THREAD`]): tokio paniği yakalar,
//!   görev `JoinError` ile biter. Ağır ve güvenilmez işler zaten
//!   `spawn_blocking` içindedir ve bu hatayı `AppError`a çevirir (posta
//!   "gösterilemedi" olur); depo kilidi zehirlenmeyi `into_inner` ile geçer.
//!   Uygulama açık kalır.
//! - **Öteki iş parçacıkları** (arayüz olay döngüsü, Android ana iş parçacığı,
//!   JNI girişleri): paniği yakalayan yoktur; iş parçacığı ölürse uygulama
//!   donuk kalır. Orada eskisi gibi süreç sonlandırılır; ön plan hizmeti
//!   süreci temiz başlatır.
//!
//! Her panik günlüğe **yalnız konumuyla** (dosya:satır) yazılır; ileti posta
//! içeriği taşıyabileceğinden günlüğe girmez (`docs/GUVENLIK.md`). Süreç
//! sonlanırken ileti, `abort` profilinde olduğu gibi yalnız sistemin çökme
//! kaydına verilir.

use std::panic::PanicHookInfo;
use std::sync::Once;

/// Çalışma ortamının iş parçacığı adı (`lib.rs::runtime` bununla kurar).
pub const ORTAM: &str = "mailhere";

/// Paniğin ardından ne yapılır.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Karar {
    /// Yalnız iş düşer; uygulama sürer.
    Surdur,
    /// Süreç sonlandırılır (kurtarılamaz iş parçacığı).
    Sonlandir,
}

/// İş parçacığının adına göre karar: yalnız çalışma ortamlarının (pencereli
/// ve etkinliksiz çekirdek) iş parçacıklarındaki panik kurtarılabilir.
pub fn karar(is_parcacigi: Option<&str>) -> Karar {
    if matches!(is_parcacigi, Some(ad) if ad == ORTAM || ad == mh_app::headless::RUNTIME_THREAD) {
        Karar::Surdur
    } else {
        Karar::Sonlandir
    }
}

/// Günlüğe giren konum: `dosya:satır:sütun`; bilinmiyorsa `bilinmiyor`.
pub fn konum(dosya_satir: Option<(&str, u32, u32)>) -> String {
    match dosya_satir {
        Some((dosya, satir, sutun)) => format!("{dosya}:{satir}:{sutun}"),
        None => "bilinmiyor".to_owned(),
    }
}

/// Panik kancasını kurar; süreçte bir kez (ikinci çağrı yok sayılır).
pub fn kur() {
    static KURULDU: Once = Once::new();
    KURULDU.call_once(|| std::panic::set_hook(Box::new(kanca)));
}

fn kanca(bilgi: &PanicHookInfo<'_>) {
    let konum = konum(bilgi.location().map(|l| (l.file(), l.line(), l.column())));
    let is_parcacigi = std::thread::current();
    match karar(is_parcacigi.name()) {
        Karar::Surdur => {
            tracing::error!(konum = %konum, "panik: iş düştü, uygulama sürüyor");
        }
        Karar::Sonlandir => {
            tracing::error!(
                konum = %konum,
                is_parcacigi = is_parcacigi.name().unwrap_or("adsız"),
                "panik: kurtarılamaz iş parçacığı, süreç sonlandırılıyor"
            );
            cokme_iletisi(&konum, ileti(bilgi));
            std::process::abort();
        }
    }
}

/// Panik iletisi (dize ise); yalnız sistemin çökme kaydına gider.
fn ileti<'a>(bilgi: &'a PanicHookInfo<'_>) -> &'a str {
    let yuk = bilgi.payload();
    yuk.downcast_ref::<&str>()
        .copied()
        .or_else(|| yuk.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("")
}

/// Android çökme kaydındaki "Abort message" (`abort` profilinin yazdığı gibi).
#[cfg(target_os = "android")]
fn cokme_iletisi(konum: &str, ileti: &str) {
    extern "C" {
        fn android_set_abort_message(msg: *const std::os::raw::c_char);
    }
    // İletideki NUL baytı dizgiyi keser; boşlukla değiştirilir.
    let metin = format!("{konum}: {ileti}").replace('\0', " ");
    if let Ok(c) = std::ffi::CString::new(metin) {
        // SAFETY: `c` çağrı boyunca yaşar; bionic iletiyi kopyalar.
        unsafe { android_set_abort_message(c.as_ptr()) };
    }
}

#[cfg(not(target_os = "android"))]
fn cokme_iletisi(konum: &str, ileti: &str) {
    eprintln!("panik: {konum}: {ileti}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yalniz_calisma_ortaminin_is_parcacigi_kurtarilir() {
        assert_eq!(karar(Some(ORTAM)), Karar::Surdur);
        // Etkinliksiz çekirdeğin çalışma ortamı (hizmet, açılış, yoklama işi).
        assert_eq!(karar(Some(mh_app::headless::RUNTIME_THREAD)), Karar::Surdur);
        // Olay döngüsü, Android ana iş parçacığı, adsız JNI iş parçacığı.
        assert_eq!(karar(Some("main")), Karar::Sonlandir);
        assert_eq!(karar(Some("mailhere-baska")), Karar::Sonlandir);
        assert_eq!(karar(Some("")), Karar::Sonlandir);
        assert_eq!(karar(None), Karar::Sonlandir);
    }

    #[test]
    fn konum_dosya_ve_satirdir() {
        assert_eq!(
            konum(Some(("crates/mh-mime/src/html.rs", 657, 31))),
            "crates/mh-mime/src/html.rs:657:31"
        );
        assert_eq!(konum(None), "bilinmiyor");
    }

    /// Çalışma ortamı [`ORTAM`] adıyla kurulur; ad değişirse karar şaşar.
    #[test]
    fn calisma_ortami_bu_adla_kurulur() {
        let rt = crate::runtime().expect("çalışma ortamı");
        let (asenkron, bloklayan) = rt.block_on(async {
            let a = tokio::spawn(async { std::thread::current().name().map(str::to_owned) });
            let b =
                tokio::task::spawn_blocking(|| std::thread::current().name().map(str::to_owned));
            (a.await.unwrap(), b.await.unwrap())
        });
        assert_eq!(karar(asenkron.as_deref()), Karar::Surdur);
        assert_eq!(karar(bloklayan.as_deref()), Karar::Surdur);
    }

    /// Ayrıştırma `spawn_blocking` içinde paniklerse görev hatayla biter,
    /// çalışma ortamı sonraki işi yürütür (çekirdek bu hatayı `AppError`a çevirir).
    #[test]
    fn bloklayan_isteki_panik_yalniz_o_isi_dusurur() {
        let rt = crate::runtime().expect("çalışma ortamı");
        let (dusen, sonraki) = rt.block_on(async {
            let dusen = tokio::task::spawn_blocking(|| {
                let s = "&0123456789şey";
                // Bilerek karakter ortasından kesim: 0.12.0'daki hatanın biçimi.
                let n = std::hint::black_box(12);
                s[..n].len()
            })
            .await;
            let sonraki = tokio::task::spawn_blocking(|| 7).await;
            (dusen, sonraki)
        });
        assert!(dusen.is_err_and(|e| e.is_panic()));
        assert_eq!(sonraki.ok(), Some(7));
    }

    /// Sürüm profili: panik süreci sonlandırmaz, yığını çözer.
    #[test]
    fn surum_profili_yigini_cozer() {
        let cargo = include_str!("../../Cargo.toml");
        let profil = cargo
            .split("[profile.release]")
            .nth(1)
            .expect("[profile.release]")
            .split("\n[")
            .next()
            .unwrap_or_default();
        let panik = profil
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with("panic"))
            .expect("panic ayarı açık yazılır");
        assert_eq!(panik.replace(' ', ""), r#"panic="unwind""#);
    }
}
