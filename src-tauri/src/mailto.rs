//! Yazma niyetinden yazma ekranının ön bilgisi.
//!
//! Başka bir uygulamadaki e-posta bağlantısı (`ACTION_VIEW` / `ACTION_SENDTO`,
//! `mailto:` şeması) Mailhere'nin yazma ekranını açar. Bağlantının kendisini
//! ortak katman ayrıştırır (`mh_app::mailto`, RFC 6068: alıcılar, bilgi, gizli,
//! konu, gövde; masaüstü kabuğuyla aynı kod). Burada yalnız niyetin Android'e
//! özgü ekleri (`EXTRA_EMAIL`, `EXTRA_CC`, `EXTRA_BCC`, `EXTRA_SUBJECT`,
//! `EXTRA_TEXT`) aynı doğrulamadan geçirilip eklenir.
//!
//! Niyet dış uygulamadan gelir, yani **güvenilmez girdidir**: adresler
//! doğrulanır ve alan başına sınırlanır, konu tek satıra iner, gövde düz metin
//! olarak ve boyca sınırlanarak alınır; bozuk ya da düşmanca bir niyet hiçbir
//! yolda paniğe yol açmaz, yalnız daha az dolu bir yazma ekranı açılır. Ek
//! iliştirilemez, hiçbir şey kendiliğinden gönderilmez. Adresler ve içerik
//! günlüğe yazılmaz.

use mh_app::mailto::{add_recipients, clean_body, clean_subject, normalize, prefill};
use mh_core::ComposePrefill;
use serde::Deserialize;

/// Niyetin ekleri (Kotlin `YazmaNiyeti`); hepsi isteğe bağlıdır.
#[derive(Deserialize, Debug, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Ekler {
    /// `EXTRA_EMAIL`: kime.
    pub alicilar: Vec<String>,
    /// `EXTRA_CC`: bilgi.
    pub bilgi: Vec<String>,
    /// `EXTRA_BCC`: gizli.
    pub gizli: Vec<String>,
    /// `EXTRA_SUBJECT`.
    pub konu: Option<String>,
    /// `EXTRA_TEXT` (düz metin).
    pub metin: Option<String>,
}

/// Niyetten yazma ekranının ön bilgisi: yeni posta, `mailto:` adresindeki
/// alanlar ve niyetin ekleriyle. Bağlantıdaki konu ve gövde ekteki konu ve
/// metinden önce gelir. Adres boşsa ("Yeni posta" kısayolu) ya da hiçbir alan
/// geçerli değilse boş bir yazma ekranı.
pub fn on_bilgi(adres: &str, ekler: &Ekler) -> ComposePrefill {
    let mut p = prefill(adres);
    for a in &ekler.alicilar {
        add_recipients(&mut p.to, a);
    }
    for a in &ekler.bilgi {
        add_recipients(&mut p.cc, a);
    }
    for a in &ekler.gizli {
        add_recipients(&mut p.bcc, a);
    }
    normalize(&mut p);
    if p.subject.is_none() {
        p.subject = ekler.konu.as_deref().and_then(clean_subject);
    }
    if p.body.is_none() {
        p.body = ekler.metin.as_deref().and_then(clean_body);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    use mh_app::mailto::{BODY_MAX, SUBJECT_MAX};
    use mh_app::routes::{compose_route, MAX_PREFILL_TO};
    use mh_core::{Address, ComposeMode};

    fn adresler(l: &[Address]) -> Vec<&str> {
        l.iter().map(|a| a.email.as_str()).collect()
    }

    #[test]
    fn baglanti_alanlari_ortak_ayristiricidan_gelir() {
        let p = on_bilgi(
            "mailto:ayse@ornek.com?cc=ali@ornek.org&bcc=can@ornek.net&subject=Toplant%C4%B1&body=Merhaba%0D%0AYar%C4%B1n",
            &Ekler::default(),
        );
        assert_eq!(p.mode, ComposeMode::New);
        assert_eq!(p.message_id, None);
        assert_eq!(p.account_id, None);
        assert_eq!(adresler(&p.to), vec!["ayse@ornek.com"]);
        assert_eq!(adresler(&p.cc), vec!["ali@ornek.org"]);
        assert_eq!(adresler(&p.bcc), vec!["can@ornek.net"]);
        assert_eq!(p.subject.as_deref(), Some("Toplantı"));
        assert_eq!(p.body.as_deref(), Some("Merhaba\nYarın"));
    }

    #[test]
    fn ekler_alanlara_eklenir_yinelenen_ilk_alanda_kalir() {
        let ekler = Ekler {
            alicilar: vec![
                "Ali Kaya <ali@ornek.org>".into(),
                "ayse@ornek.com".into(),
                "bozuk".into(),
            ],
            bilgi: vec!["AYSE@ornek.com".into(), "can@ornek.net".into()],
            gizli: vec!["can@ornek.net, deniz@ornek.com".into()],
            ..Ekler::default()
        };
        let p = on_bilgi("mailto:ayse@ornek.com", &ekler);
        assert_eq!(
            p.to,
            vec![
                Address::new(None, "ayse@ornek.com"),
                Address::new(Some("Ali Kaya"), "ali@ornek.org"),
            ]
        );
        assert_eq!(adresler(&p.cc), vec!["can@ornek.net"]);
        assert_eq!(adresler(&p.bcc), vec!["deniz@ornek.com"]);
    }

    #[test]
    fn ek_konu_ve_metin_baglantida_yoksa_alinir_ve_temizlenir() {
        let ekler = Ekler {
            konu: Some("Rapor\r\nBcc: x@y.z".into()),
            metin: Some("Birinci satır\r\nİkinci satır\u{0}".into()),
            ..Ekler::default()
        };
        let p = on_bilgi("mailto:ayse@ornek.com", &ekler);
        let konu = p.subject.as_deref().unwrap_or_default();
        assert!(!konu.contains('\r') && !konu.contains('\n'), "{konu:?}");
        assert!(konu.starts_with("Rapor"));
        assert_eq!(p.body.as_deref(), Some("Birinci satır\nİkinci satır"));
        // Bağlantıdaki konu ve gövde ekten önce gelir.
        let p = on_bilgi("mailto:ayse@ornek.com?subject=Asil&body=Govde", &ekler);
        assert_eq!(p.subject.as_deref(), Some("Asil"));
        assert_eq!(p.body.as_deref(), Some("Govde"));
        // Boş ek alan sayılmaz.
        let bos = Ekler {
            konu: Some("  \r\n ".into()),
            metin: Some(String::new()),
            ..Ekler::default()
        };
        let p = on_bilgi("mailto:ayse@ornek.com", &bos);
        assert_eq!(p.subject, None);
        assert_eq!(p.body, None);
    }

    #[test]
    fn dev_ve_bozuk_ekler_sinirlanir_panik_yok() {
        let cok: Vec<String> = (0..200).map(|i| format!("kisi{i}@ornek.com")).collect();
        let ekler = Ekler {
            alicilar: cok.clone(),
            bilgi: vec![cok.join(","), "%ff<>\u{0}".into()],
            gizli: vec!["\"\"\"".into(), ",,,;;;".into()],
            konu: Some("k".repeat(10_000)),
            metin: Some("m".repeat(100_000)),
        };
        let p = on_bilgi("mailto:%ff%%<>", &ekler);
        assert_eq!(p.to.len(), MAX_PREFILL_TO);
        // Bilgi alanındakilerin ilk yirmisi zaten kime alanındadır.
        assert!(p.cc.len() <= MAX_PREFILL_TO);
        assert!(p
            .cc
            .iter()
            .all(|c| !p.to.iter().any(|t| t.email == c.email)));
        assert!(p.bcc.is_empty());
        assert_eq!(
            p.subject.as_deref().map(|s| s.chars().count()),
            Some(SUBJECT_MAX)
        );
        assert_eq!(p.body.as_deref().map(|s| s.chars().count()), Some(BODY_MAX));
    }

    #[test]
    fn kisayol_bos_yazma_ekrani_ve_rota() {
        // "Yeni posta" kısayolu: adres yok, boş yazma ekranı.
        let bos = on_bilgi("", &Ekler::default());
        assert!(bos.to.is_empty() && bos.cc.is_empty() && bos.bcc.is_empty());
        assert_eq!((bos.subject.clone(), bos.body.clone()), (None, None));
        assert_eq!(compose_route(&bos), "compose/new/0");
        // Rota alanları taşır; `+` kodlanır, arayüz geri çözer.
        let p = on_bilgi(
            "mailto:ayse+liste@ornek.com",
            &Ekler {
                konu: Some("Selam".into()),
                ..Ekler::default()
            },
        );
        assert_eq!(
            compose_route(&p),
            "compose/new/0?to=ayse%2Bliste%40ornek.com&subject=Selam"
        );
    }

    #[test]
    fn ekler_kotlin_bicimini_okur() {
        let e: Ekler = serde_json::from_str(
            r#"{"alicilar":["a@ornek.com"],"bilgi":["b@ornek.com"],"gizli":["c@ornek.com"],"konu":"K","metin":"M"}"#,
        )
        .unwrap();
        assert_eq!(e.alicilar, vec!["a@ornek.com"]);
        assert_eq!(e.bilgi, vec!["b@ornek.com"]);
        assert_eq!(e.gizli, vec!["c@ornek.com"]);
        assert_eq!(
            (e.konu.as_deref(), e.metin.as_deref()),
            (Some("K"), Some("M"))
        );
        assert_eq!(
            serde_json::from_str::<Ekler>("{}").unwrap(),
            Ekler::default()
        );
    }
}
