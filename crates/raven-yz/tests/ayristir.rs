//! Kayıtlı gerçek sağlayıcı çıktılarıyla akış ayrıştırıcı testleri.
//! Örnekler `claude -p --output-format stream-json --verbose`, `codex exec --json` ve
//! `opencode run -m opencode-go/deepseek-v4.1-flash --variant high --format json` komutlarından
//! gerçekten çalıştırılıp `tests/veri/` altına kaydedildi.

use raven_yz::ayristir::{AkisAyristirici, kisalt};
use raven_yz::olay::{Bitis, Olay};
use raven_yz::saglayici::Saglayici;

fn ornek(ad: &str) -> String {
    let yol = format!("{}/tests/veri/{ad}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&yol).unwrap_or_else(|e| panic!("{yol} okunamadı: {e}"))
}

fn ayristir(sag: Saglayici, ad: &str) -> (Vec<Olay>, AkisAyristirici) {
    let mut a = AkisAyristirici::yeni(sag);
    let mut olaylar = Vec::new();
    for satir in ornek(ad).lines() {
        olaylar.extend(a.satir(satir));
    }
    (olaylar, a)
}

fn metin(o: &[Olay]) -> String {
    o.iter()
        .filter_map(|x| if let Olay::Metin(t) = x { Some(t.as_str()) } else { None })
        .collect()
}

fn bitis(o: &[Olay]) -> Option<&Bitis> {
    o.iter().find_map(|x| if let Olay::Bitis(b) = x { Some(b) } else { None })
}

#[test]
fn claude_kayitli_akis() {
    let (o, a) = ayristir(Saglayici::Claude, "claude.jsonl");
    assert!(metin(&o).contains("TAMAM"));
    assert_eq!(metin(&o).split_whitespace().collect::<Vec<_>>().join(" "), "TAMAM");
    assert!(o.iter().any(|x| matches!(x, Olay::Oturum(id) if !id.is_empty())));
    assert!(!o.iter().any(|x| matches!(x, Olay::Hata(_))));
    let b = bitis(&o).expect("Claude result olayı bitiş üretmeli");
    assert!(b.basarili);
    assert!(b.maliyet.is_some_and(|m| m > 0.0));
    assert!(b.giris_token.is_some_and(|g| g > 0));
    assert_eq!(b.cikis_token, Some(7));
    assert!(b.sure_ms.is_some());
    assert!(a.bitti());
}

#[test]
fn codex_kayitli_akis() {
    let (o, a) = ayristir(Saglayici::Codex, "codex.jsonl");
    assert!(metin(&o).contains("TAMAM"));
    assert!(o.iter().any(|x| matches!(x, Olay::Oturum(id) if id.starts_with("01a28"))));
    assert!(!o.iter().any(|x| matches!(x, Olay::Hata(_))), "config uyarıları hata sayılmamalı");
    let b = bitis(&o).expect("turn.completed bitiş üretmeli");
    assert!(b.basarili);
    assert_eq!(b.giris_token, Some(26216));
    assert_eq!(b.cikis_token, Some(7));
    assert_eq!(b.toplam_token, Some(26223));
    assert_eq!(b.maliyet, None);
    assert!(a.bitti());
}

#[test]
fn opencode_kayitli_akis() {
    let (o, a) = ayristir(Saglayici::DeepSeek, "opencode.jsonl");
    assert_eq!(metin(&o), "TAMAM");
    assert!(o.iter().any(|x| matches!(x, Olay::Oturum(id) if id.starts_with("ses_"))));
    let b = bitis(&o).expect("step_finish bitiş üretmeli");
    assert!(b.basarili);
    assert!(b.maliyet.is_some_and(|m| (m - 0.001564326).abs() < 1e-9));
    assert_eq!(b.giris_token, Some(10253));
    assert_eq!(b.cikis_token, Some(35));
    assert_eq!(b.toplam_token, Some(12080));
    assert!(b.sure_ms.is_some());
    assert_eq!(o.iter().filter(|x| matches!(x, Olay::Bitis(_))).count(), 1);
    assert!(a.bitti());
}

#[test]
fn opencode_arac_cagrisi_ve_sonucu() {
    let (o, a) = ayristir(Saglayici::DeepSeek, "opencode_arac.jsonl");
    let arac = o.iter().find_map(|x| if let Olay::Arac(a) = x { Some(a) } else { None }).expect("araç çağrısı yok");
    assert_eq!(arac.ad, "bash");
    assert!(arac.ozet.contains("raven"), "özet komutu içermeli: {}", arac.ozet);
    let sonuc = o
        .iter()
        .find_map(|x| if let Olay::AracSonuc(s) = x { Some(s) } else { None })
        .expect("araç sonucu yok");
    assert!(!sonuc.hata);
    assert!(!sonuc.sonuc.is_empty(), "sonuç kısaltılmış çıktı içermeli");
    assert!(sonuc.sonuc.chars().count() <= 240);
    assert!(sonuc.sonuc.contains("warning") || sonuc.sonuc.contains("raven <komut>"));
    assert!(metin(&o).contains("raven <komut>"));
    let b = bitis(&o).expect("bitiş yok");
    assert!(b.basarili);
    assert!(b.maliyet.is_some_and(|m| m > 0.002));
    assert_eq!(b.toplam_token, Some(26394));
    assert_eq!(o.iter().filter(|x| matches!(x, Olay::Bitis(_))).count(), 1, "ara adım bitiş üretmemeli");
    assert!(a.bitti());
}

#[test]
fn claude_arac_ve_tool_result() {
    let mut a = AkisAyristirici::yeni(Saglayici::Claude);
    let satirlar = [
        r#"{"type":"assistant","session_id":"s1","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"raven kare 1.5"}}]}}"#,
        r#"{"type":"assistant","session_id":"s1","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"raven kare 1.5"}}]}}"#,
        r#"{"type":"user","session_id":"s1","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":[{"type":"text","text":"kare alındı 1.5 sn"}]}]}}"#,
        r#"{"type":"result","subtype":"success","is_error":false,"result":"bitti","session_id":"s1","duration_ms":12,"total_cost_usd":0.01,"usage":{"input_tokens":10,"output_tokens":2}}"#,
    ];
    let mut o = Vec::new();
    for s in satirlar {
        o.extend(a.satir(s));
    }
    let araclar: Vec<_> = o.iter().filter_map(|x| if let Olay::Arac(c) = x { Some(c) } else { None }).collect();
    assert_eq!(araclar.len(), 1, "aynı kimlikli araç iki kez yazılmamalı");
    assert_eq!(araclar[0].ad, "Bash");
    assert!(araclar[0].ozet.contains("raven kare 1.5"));
    let sonuc = o.iter().find_map(|x| if let Olay::AracSonuc(s) = x { Some(s) } else { None }).unwrap();
    assert_eq!(sonuc.ad.as_deref(), Some("Bash"));
    assert_eq!(sonuc.sonuc, "kare alındı 1.5 sn");
    assert!(!sonuc.hata);
    let b = bitis(&o).unwrap();
    assert!(b.basarili);
    assert_eq!(b.giris_token, Some(10));
    assert_eq!(b.cikis_token, Some(2));
}

#[test]
fn claude_hatasi_kirmizi_olay() {
    let mut a = AkisAyristirici::yeni(Saglayici::Claude);
    let mut o = Vec::new();
    for s in [
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"deniyorum"}]}}"#,
        r#"{"type":"result","subtype":"error_during_execution","is_error":true,"result":"Açık proje yok","usage":{"input_tokens":1,"output_tokens":0}}"#,
    ] {
        o.extend(a.satir(s));
    }
    assert!(o.iter().any(|x| matches!(x, Olay::Hata(m) if m == "Açık proje yok")));
    let b = bitis(&o).unwrap();
    assert!(!b.basarili);
    assert!(a.hata_var());
}

#[test]
fn codex_komut_ve_mcp_araclari() {
    let mut a = AkisAyristirici::yeni(Saglayici::Codex);
    let mut o = Vec::new();
    for s in [
        r#"{"type":"thread.started","thread_id":"th-1"}"#,
        r#"{"type":"item.started","item":{"id":"i1","type":"command_execution","command":"raven --yardim"}}"#,
        r#"{"type":"item.completed","item":{"id":"i1","type":"command_execution","command":"raven --yardim","aggregated_output":"raven <komut>","exit_code":0,"status":"completed"}}"#,
        r#"{"type":"item.completed","item":{"id":"i2","type":"mcp_tool_call","server":"raven","tool":"raven_projeler","arguments":{},"result":{"content":[{"type":"text","text":"2 proje"}]},"error":null,"status":"completed"}}"#,
        r#"{"type":"item.completed","item":{"id":"i3","type":"agent_message","text":"Tamam"}}"#,
        r#"{"type":"turn.completed","usage":{"input_tokens":100,"output_tokens":4}}"#,
    ] {
        o.extend(a.satir(s));
    }
    let araclar: Vec<_> = o.iter().filter_map(|x| if let Olay::Arac(c) = x { Some(c) } else { None }).collect();
    assert_eq!(araclar.len(), 2, "komut ve mcp aracı başlamalı, mcp tamamlanınca tekrar başlamamalı");
    let sonuclar: Vec<_> = o.iter().filter_map(|x| if let Olay::AracSonuc(s) = x { Some(s) } else { None }).collect();
    assert_eq!(sonuclar.len(), 2);
    assert!(sonuclar[0].sonuc.contains("raven <komut>"));
    assert!(!sonuclar[0].hata);
    assert_eq!(sonuclar[1].sonuc, "2 proje");
    let b = bitis(&o).unwrap();
    assert!(b.basarili);
    assert_eq!(b.toplam_token, Some(104));
}

#[test]
fn kapanis_iptal_ve_bos_satir() {
    let mut a = AkisAyristirici::yeni(Saglayici::DeepSeek);
    assert!(a.satir("Reconnecting...").is_empty());
    let o = a.satir(r#"{"type":"text","sessionID":"ses_x","part":{"id":"p1","text":"yarım"}}"#);
    assert!(o.iter().any(|x| matches!(x, Olay::Metin(t) if t == "yarım")));
    let k = a.kapanis(false, true);
    let b = k.iter().find_map(|x| if let Olay::Bitis(b) = x { Some(b) } else { None }).unwrap();
    assert!(b.iptal);
    assert!(!b.basarili);
    assert!(a.kapanis(false, true).is_empty(), "ikinci kapanış olay üretmez");
}

#[test]
fn kisaltma_tek_satir_ve_elips() {
    assert_eq!(kisalt("a\n  b\tc", 20), "a b c");
    let k = kisalt("abcdefghij", 5);
    assert_eq!(k, "abcd…");
    assert!(k.chars().count() <= 5);
}
