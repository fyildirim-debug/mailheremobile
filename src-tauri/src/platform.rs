//! Android kabuğunun `Platform` uygulaması: sistem bildirimi (hesap başına
//! gruplu, eylemli; `notify.rs`), tek pencere
//! (hızlı okuma ve yazma aynı pencerede açılır), sistemin dosya seçici ve
//! kaydet penceresi, `FileProvider` ile açma / paylaşma, açılış hatası.

use std::path::{Path, PathBuf};

use mh_app::routes::compose_route;
use mh_app::state::internal;
use mh_app::{BoxFut, Confirm, Platform};
use mh_core::{
    events, AppError, AppResult, ComposePrefill, MessageId, NavigateEvent, NotifyEvent, OpenEvent,
    Settings,
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

pub struct AndroidPlatform;

impl Platform for AndroidPlatform {
    /// Sistem bildirimi; düğmeler kullanıcının ayarından (İstenmeyen yalnız
    /// hesabın `junk` kutusu varsa). Pencere yok edilmiş olsa da çalışır
    /// (JNI köprüsü). Masaüstü geliştirme ikilisinde işletim sisteminin
    /// ortak bildirimi.
    fn notify(&self, app: &AppHandle, ev: NotifyEvent, settings: &Settings) {
        if !cfg!(target_os = "android") {
            return mh_app::notify::native(app, &ev);
        }
        let has_junk = app
            .try_state::<mh_app::AppState>()
            .map(|s| mh_app::notify_actions::has_junk(&s, &ev.message.account_id).unwrap_or(false))
            .unwrap_or(false);
        crate::notify::show(&ev, settings, has_junk);
    }

    /// Yeni postadaki doğrulama kodu (`Settings.otp_auto_copy`): Kotlin
    /// `ClipboardManager` ile, hassas içerik işaretiyle yazar. Pencere ve
    /// odak gerekmez (Android panoya arka plandan yazmaya izin verir; yalnız
    /// okumak odak ister). `true`, isteğin sisteme verildiğini söyler:
    /// üreticinin pano kısıtı yazmayı sessizce yok sayabilir (`kopru::panoya_yaz`).
    fn copy_text(&self, _app: &AppHandle, text: &str) -> bool {
        crate::kopru::panoya_yaz(text).unwrap_or(false)
    }

    /// Android'de tepsi ya da rozet yok; sayacı arayüz `mh:changed` ile
    /// yeniler. Okunan, taşınan ya da silinen postaların bildirimleri burada
    /// kalkar (başka cihazda okunanlar dahil).
    fn counts_changed(&self, _app: &AppHandle) {
        crate::notify::reconcile_soon();
    }

    /// IDLE ya da anlık akış "yeni veri" dedi: işlemci eşitleme ve bildirim
    /// bitene dek uyanık (`kopru::uyanik_tut`).
    fn keep_awake(&self, _app: &AppHandle) {
        crate::cekirdek::uyanik_tut();
    }

    /// Kart penceresi yok; sessize alma bildirim kararında uygulanır.
    fn muted(&self, _app: &AppHandle) {}

    /// Pencere yok edilmişse (anlık bildirim açık, görev kaydırılmış) olay
    /// gidecek yer bulamaz ve sessizce düşer; posta, kullanıcı bildirime
    /// dokununca açılan yeni süreçte açılır.
    fn open_main(&self, app: &AppHandle, id: Option<MessageId>) {
        if let Some(id) = id {
            if let Err(e) = app.emit_to(crate::MAIN, events::OPEN, OpenEvent { id }) {
                tracing::warn!(error = %e, "açma olayı gönderilemedi");
            }
        }
    }

    fn open_quick(&self, app: &AppHandle, id: MessageId) -> AppResult<()> {
        self.open_main(app, Some(id));
        Ok(())
    }

    /// Ayrı yazma penceresi yoktur: ana pencere `mh:navigate` olayıyla rotayı
    /// yığına iter (`mh_core::events::NAVIGATE`, `NavigateEvent`).
    fn open_compose(&self, app: &AppHandle, prefill: &ComposePrefill) -> AppResult<()> {
        let route = compose_route(prefill);
        app.emit_to(crate::MAIN, events::NAVIGATE, NavigateEvent { route })
            .map_err(internal)
    }

    /// Güvenli türler `ACTION_VIEW` ile uygun uygulamada açılır; diğerleri
    /// (betik, paket vb.) yalnız paylaşım sayfasına verilir, kullanıcı hangi
    /// uygulamanın alacağını bilerek seçer.
    fn open_file(&self, app: &AppHandle, path: &Path, mime: &str, direct: bool) -> AppResult<()> {
        if direct {
            crate::files::open(app, path, mime)
        } else {
            crate::files::share(app, path, mime)
        }
    }

    fn save_file<'a>(
        &'a self,
        window: &'a WebviewWindow,
        suggested: &'a str,
        bytes: Vec<u8>,
    ) -> BoxFut<'a, AppResult<Option<String>>> {
        Box::pin(crate::files::save(window, suggested, bytes))
    }

    fn pick_files<'a>(&'a self, window: &'a WebviewWindow) -> BoxFut<'a, AppResult<Vec<PathBuf>>> {
        Box::pin(crate::files::pick(window))
    }

    fn confirm<'a>(
        &'a self,
        window: &'a WebviewWindow,
        req: Confirm,
    ) -> BoxFut<'a, AppResult<bool>> {
        Box::pin(async move {
            let (tx, rx) = tokio::sync::oneshot::channel();
            // Android'de iletişim kutusunun ayrı bir ebeveyni yoktur (tek etkinlik).
            window
                .dialog()
                .message(req.message)
                .title(req.title)
                .kind(MessageDialogKind::Warning)
                .buttons(MessageDialogButtons::OkCancelCustom(
                    req.ok.into(),
                    req.cancel.into(),
                ))
                .show(move |ok| {
                    let _ = tx.send(ok);
                });
            rx.await.map_err(internal)
        })
    }

    /// Açılışta veritabanı ya da kasa açılamadı: pencere açılmadan sorunu ve
    /// çözümü anlatan bir iletişim kutusu gösterilir, kapatılınca uygulama
    /// çıkar. Hiçbir dosya silinmez.
    fn fatal(&self, app: &AppHandle, e: &AppError) {
        let exit = app.clone();
        app.dialog()
            .message(e.message.clone())
            .title("Mailhere açılamadı")
            .kind(MessageDialogKind::Error)
            .buttons(MessageDialogButtons::OkCustom("Kapat".into()))
            .show(move |_| exit.exit(1));
    }

    /// Pencereli çekirdek açılıyor (olağan açılış ya da parola kilidi
    /// açıldı): süreçte etkinliksiz çekirdek varsa yerini bırakır (tek çekirdek).
    fn core_starting(&self, _app: &AppHandle) {
        crate::cekirdek::tauri_kuruluyor();
    }

    /// Çekirdek hazır: kapı Tauri'ye geçer, bekleyen bildirim eylemleri
    /// uygulanır, "Mailhere kilitli" bildirimi (varsa) kalkar. Kilit açılınca
    /// pencere çoktan yüklüdür: açılacak posta beklemeden açılır.
    fn core_ready(&self, app: &AppHandle) {
        crate::cekirdek::tauri_hazir(app.clone());
        crate::eylem::setup(app);
        if app.get_webview_window(crate::MAIN).is_some() {
            crate::eylem::page_loaded(app);
        }
        if let Err(e) = crate::kopru::kilitli_kaldir() {
            if cfg!(target_os = "android") {
                tracing::debug!(error = %e, "kilit bildirimi kaldırılamadı");
            }
        }
    }

    /// Çekirdek açılamadı: kapı boşalır.
    fn core_failed(&self, _app: &AppHandle) {
        crate::cekirdek::tauri_vazgec();
    }

    /// Android'de süreç yeniden açılamaz (`restart` masaüstü işidir): süreç
    /// kapanır, kullanıcı uygulamayı yeniden açar; bekleyen sıfırlama o
    /// açılışta uygulanır.
    fn restart(&self, app: &AppHandle) {
        app.exit(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yazma_olayi_rota_tasir() {
        let prefill = ComposePrefill::new(mh_core::ComposeMode::Reply, Some(7));
        let ev = NavigateEvent {
            route: compose_route(&prefill),
        };
        assert_eq!(
            serde_json::to_value(&ev).unwrap(),
            serde_json::json!({ "route": "compose/reply/7" })
        );
        assert_eq!(events::NAVIGATE, "mh:navigate");
    }
}
