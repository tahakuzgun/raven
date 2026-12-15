//! Sol panel (sahneler, katmanlar) ve seçili öğenin özellikleri.

use super::duzenleyici::{Duzenleyici, deger_koy};
use super::tema::{self, simge};
use eframe::egui::{self, Color32, CornerRadius, Rect, Sense, Ui, Vec2, pos2};
use raven_model::{Anahtar, Anim, Davranis, Hiza, Icerik, Kamera, Karisim, Katman, Ozellik, Sahne, Yumusatma};

pub fn sahneler_ve_katmanlar(d: &mut Duzenleyici, ui: &mut Ui) {
    let yarisi = (ui.available_height() * 0.42).max(120.0);
    ui.horizontal(|ui| {
        tema::baslik(ui, "SCENES");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if tema::simge_dugme(ui, simge::SIL, "Delete selected scene", false).clicked() {
                sahne_sil(d);
            }
            if tema::simge_dugme(ui, simge::KOPYA, "Duplicate scene", false).clicked() {
                sahne_ekle(d, true);
            }
            if tema::simge_dugme(ui, simge::ARTI, "Add empty scene", false).clicked() {
                sahne_ekle(d, false);
            }
        });
    });
    let n = d.c.proje.sahneler.len();
    let secili = d.secili_sahne;
    let mut git = None;
    egui::ScrollArea::vertical().id_salt("sahne_listesi").max_height(yarisi).auto_shrink([false, true]).show_rows(ui, 26.0, n, |ui, aralik| {
        for i in aralik {
            let s = &d.c.proje.sahneler[i];
            let (r, y) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::click());
            let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.1);
            let zemin = if i == secili { Color32::from_rgb(52, 45, 104) } else { tema::KART2.gamma_multiply(h) };
            ui.painter().rect_filled(r, CornerRadius::same(6), zemin);
            let p = ui.painter().with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 46.0, r.bottom())));
            p.text(pos2(r.left() + 8.0, r.center().y), egui::Align2::LEFT_CENTER, &s.ad, tema::font(12.5), tema::YAZI);
            ui.painter().text(pos2(r.right() - 6.0, r.center().y), egui::Align2::RIGHT_CENTER, tema::sure_yazi(s.bas), tema::font(11.0), tema::SONUK);
            if y.clicked() {
                git = Some(s.bas + s.gecis.min(s.sure * 0.5) + 0.01);
            }
        }
    });
    if let Some(t) = git {
        d.git(t);
        d.secili = None;
        d.cizelge.gorunur_yap(t);
    }

    ui.add_space(8.0);
    ui.separator();
    ui.horizontal(|ui| {
        tema::baslik(ui, "LAYERS");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.menu_button("+ Add", |ui| ekle_menusu(d, ui));
        });
    });
    let Some(s) = d.c.proje.sahneler.get(d.secili_sahne) else {
        ui.label(egui::RichText::new("No scenes. Use + to add one.").color(tema::SONUK));
        return;
    };
    let satirlar: Vec<(usize, String, String, bool, bool, &'static str)> =
        s.katmanlar.iter().enumerate().rev().map(|(i, k)| (i, k.id.clone(), k.ad.clone(), k.gorunur, k.kilitli, tur_adi(&k.icerik))).collect();
    let mut islem: Option<(usize, u8)> = None;
    egui::ScrollArea::vertical().id_salt("katman_listesi").auto_shrink([false, false]).show(ui, |ui| {
        for (i, id, ad, gorunur, kilitli, tur) in satirlar {
            let secili = d.secili.as_deref() == Some(id.as_str());
            let (r, y) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::click());
            let h = ui.ctx().animate_bool_with_time(y.id, y.hovered(), 0.1);
            ui.painter().rect_filled(r, CornerRadius::same(6), if secili { Color32::from_rgb(28, 78, 80) } else { tema::KART2.gamma_multiply(h) });
            let goz = Rect::from_min_size(r.min + Vec2::new(2.0, 3.0), Vec2::splat(24.0));
            let kilit = Rect::from_min_size(r.min + Vec2::new(26.0, 3.0), Vec2::splat(24.0));
            let g = ui.interact(goz, ui.scope_id().with(("goz", &id)), Sense::click()).on_hover_text("Göster/gizle");
            let k = ui.interact(kilit, ui.scope_id().with(("kilit", &id)), Sense::click()).on_hover_text("Kilitle (ekranda tıklanmaz)");
            ui.painter().text(goz.center(), egui::Align2::CENTER_CENTER, simge::GOZ, tema::simge_font(12.5), if gorunur { tema::YAZI } else { tema::CIZGI });
            ui.painter().text(kilit.center(), egui::Align2::CENTER_CENTER, if kilitli { simge::KILIT } else { simge::ACIK }, tema::simge_font(11.5), if kilitli { tema::KEHRIBAR } else { tema::CIZGI });
            let p = ui.painter().with_clip_rect(Rect::from_min_max(r.min, pos2(r.right() - 52.0, r.bottom())));
            p.text(pos2(r.left() + 56.0, r.center().y), egui::Align2::LEFT_CENTER, &ad, tema::font(12.5), if gorunur { tema::YAZI } else { tema::SONUK });
            ui.painter().text(pos2(r.right() - 6.0, r.center().y), egui::Align2::RIGHT_CENTER, tur, tema::font(10.0), tema::SONUK);
            if g.clicked() {
                islem = Some((i, 0));
            } else if k.clicked() {
                islem = Some((i, 1));
            } else if y.clicked() {
                d.secili = Some(id.clone());
                d.yan.ozellik_sekmesi();
            }
            y.context_menu(|ui| {
                for (no, ad) in [(2u8, "Öne al"), (3, "Arkaya at"), (4, "Çoğalt"), (5, "Sil")] {
                    if ui.button(ad).clicked() {
                        d.secili = Some(id.clone());
                        islem = Some((i, no));
                        ui.close();
                    }
                }
            });
        }
    });
    let Some((i, no)) = islem else { return };
    match no {
        4 => d.katman_cogalt(),
        5 => d.katman_sil(),
        _ => {
            d.degisecek();
            let l = &mut d.c.proje.sahneler[d.secili_sahne].katmanlar;
            match no {
                0 => l[i].gorunur = !l[i].gorunur,
                1 => l[i].kilitli = !l[i].kilitli,
                2 if i + 1 < l.len() => l.swap(i, i + 1),
                3 if i > 0 => l.swap(i, i - 1),
                _ => {}
            }
        }
    }
}

fn ekle_menusu(d: &mut Duzenleyici, ui: &mut Ui) {
    let secenekler: [(&str, fn() -> Icerik); 7] = [
        ("Yazı", || Icerik::Yazi { metin: "Yazı".into(), font: "kalin".into(), boyut: 80.0, renk: "#ffffff".into(), hiza: Hiza::Orta, golge: true, ek: None }),
        ("Renk katmanı", || Icerik::Duz { renk: "#101426".into(), w: 0.0, h: 0.0 }),
        ("Şekil (daire)", || Icerik::Sekil { yol: "M1160 540 C1160 650 1070 740 960 740 C850 740 760 650 760 540 C760 430 850 340 960 340 C1070 340 1160 430 1160 540 Z".into(), dolgu: "#8b76ee".into(), cizgi: String::new(), kalinlik: 0.0, kirp: Anim::Sabit(1.0), kesik: None }),
        ("Yağmur", || Icerik::Yagmur { guc: 1.0 }),
        ("Toz zerreleri", || Icerik::Toz { x: 400.0, y: 150.0, w: 1100.0, h: 700.0 }),
        ("Rust sahnesi (yeni)", || Icerik::Betik { ad: String::new(), ayar: serde_json::Value::Null }),
        ("Kuzgun açılışı", || Icerik::Betik { ad: "kuzgun".into(), ayar: serde_json::Value::Null }),
    ];
    for (ad, yap) in secenekler {
        if ui.button(ad).clicked() {
            let mut icerik = yap();
            if let Icerik::Betik { ad, .. } = &mut icerik
                && ad.is_empty()
            {
                let klasor = d.c.dizin.join("betik");
                let mut n = 1;
                while klasor.join(format!("sahne{n}.rs")).exists() {
                    n += 1;
                }
                *ad = format!("sahne{n}");
                let _ = std::fs::create_dir_all(&klasor);
                let _ = std::fs::write(klasor.join(format!("{ad}.rs")), crate::betik::ORNEK_SAHNE);
            }
            d.katman_ekle(ad, icerik);
            d.yan.ozellik_sekmesi();
            ui.close();
        }
    }
    ui.separator();
    ui.menu_button("Visual effects (VFX)", |ui| {
        for (ad, baslik, ayarlar) in raven_gpu::EFEKTLER {
            if ui.button(baslik).clicked() {
                let deger = ayarlar.iter().map(|a| a.1).collect();
                // Ateş kendi dikdörtgeninde; ötekiler bütün görüntüye uygulanır.
                let (w, h) = if ad == "ates" { (600.0, 500.0) } else { (0.0, 0.0) };
                d.katman_ekle(baslik, Icerik::Efekt { ad: ad.into(), deger, resim: String::new(), w, h });
                if let Some(k) = d.katman_mut() {
                    k.ekran = true;
                    if ad == "ates" {
                        k.x = Anim::Sabit(660.0);
                        k.y = Anim::Sabit(560.0);
                    }
                }
                d.yan.ozellik_sekmesi();
                ui.close();
            }
        }
        if ui.button("Custom effect (WGSL file)").clicked() {
            let klasor = d.c.dizin.join("efekt");
            let mut n = 1;
            while klasor.join(format!("efekt{n}.wgsl")).exists() {
                n += 1;
            }
            let _ = std::fs::create_dir_all(&klasor);
            let _ = std::fs::write(klasor.join(format!("efekt{n}.wgsl")), ORNEK_EFEKT);
            d.katman_ekle("kendi efektim", Icerik::Efekt { ad: format!("efekt{n}"), deger: vec![0.5], resim: String::new(), w: 0.0, h: 0.0 });
            d.yan.ozellik_sekmesi();
            ui.close();
        }
    });
    ui.label(egui::RichText::new("Drag image, video, or audio files into the window.").color(tema::SONUK).size(11.5));
}

const ORNEK_EFEKT: &str = "// Kaydettiğinde Raven anında yeniler. zemin(p): alttaki görüntü, e.zaman: saniye, e.d0.x: ilk ayar.
fn efekt(uv: vec2<f32>, ekran: vec2<f32>) -> vec4<f32> {
    let kayma = vec2<f32>(sin(uv.y * 40.0 + e.zaman * 3.0), 0.0) * 0.004 * e.d0.x;
    let r = zemin(ekran + kayma).r;
    let g = zemin(ekran).g;
    let b = zemin(ekran - kayma).b;
    return vec4<f32>(r, g, b, 1.0);
}
";

fn sahne_ekle(d: &mut Duzenleyici, kopya: bool) {
    let i = d.secili_sahne;
    let (bas, sure) = d.c.proje.sahneler.get(i).map_or((0.0, 0.0), |s| (s.bas, s.sure));
    d.degisecek();
    let mut n = d.c.proje.sahneler.len() + 1;
    while d.c.proje.sahneler.iter().any(|s| s.id == format!("s{n:02}")) {
        n += 1;
    }
    let mut yeni = match d.c.proje.sahneler.get(i).filter(|_| kopya) {
        Some(s) => s.clone(),
        None => crate::kutuphane::sahne("", "yeni sahne", 0.0, 5.0, vec![]),
    };
    yeni.id = format!("s{n:02}");
    yeni.bas = bas + sure;
    let uzunluk = yeni.sure;
    let yer = if d.c.proje.sahneler.is_empty() { 0 } else { i + 1 };
    for s in d.c.proje.sahneler.iter_mut().skip(yer) {
        s.bas += uzunluk;
    }
    d.c.proje.sahneler.insert(yer, yeni);
    d.git(bas + sure + 0.01);
}

fn sahne_sil(d: &mut Duzenleyici) {
    let i = d.secili_sahne;
    if i >= d.c.proje.sahneler.len() {
        return;
    }
    d.degisecek();
    let s = d.c.proje.sahneler.remove(i);
    for x in d.c.proje.sahneler.iter_mut().skip(i) {
        x.bas -= s.sure;
    }
    d.secili = None;
    d.git(s.bas);
}

pub fn tur_adi(i: &Icerik) -> &'static str {
    match i {
        Icerik::Resim { .. } => "image",
        Icerik::IkiPoz { .. } => "two pose",
        Icerik::Dizi { .. } => "frame sequence",
        Icerik::Agiz { .. } => "talking mouth",
        Icerik::Video { .. } => "video",
        Icerik::Duz { .. } => "color",
        Icerik::Sekil { .. } => "shape",
        Icerik::Yazi { .. } => "text",
        Icerik::Panorama { .. } => "panorama",
        Icerik::Su { .. } => "water",
        Icerik::Yagmur { .. } => "rain",
        Icerik::Toz { .. } => "dust",
        Icerik::Buhar { .. } => "steam",
        Icerik::Kus { .. } => "bird",
        Icerik::Grup { .. } => "group",
        Icerik::Betik { .. } => "rust",
        Icerik::Efekt { .. } => "effect",
    }
}

// ───── özellikler ─────

/// Sayı alanı: değer + "anahtar kare" düğmesi. Değiştiyse true.
fn anim_satiri(ui: &mut Ui, ad: &str, a: &mut Anim, t: f64, hiz: f64) -> bool {
    let mut degisti = false;
    ui.label(egui::RichText::new(super::english_label(ad)).color(tema::SONUK));
    ui.horizontal(|ui| {
        let mut v = a.deger(t);
        if ui.add(egui::DragValue::new(&mut v).speed(hiz).max_decimals(3)).changed() {
            deger_koy(a, t, v);
            degisti = true;
        }
        let anahtarli = matches!(a, Anim::Anahtarlar(_));
        let dugme = egui::Button::new(egui::RichText::new(if anahtarli { "◆" } else { "◇" }).color(if anahtarli { tema::KEHRIBAR } else { tema::SONUK })).frame(false);
        let y = ui.add(dugme).on_hover_text("Bu ana anahtar kare koy. Sağ tık: anahtarları kaldır.");
        if y.clicked() {
            match a {
                Anim::Sabit(s) => *a = Anim::Anahtarlar(vec![Anahtar { t, d: *s, e: Yumusatma::Yumusak }]),
                Anim::Anahtarlar(_) => deger_koy(a, t, v),
            }
            degisti = true;
        }
        if y.secondary_clicked() && anahtarli {
            *a = Anim::Sabit(v);
            degisti = true;
        }
    });
    ui.end_row();
    degisti
}

fn renk_secici(ui: &mut Ui, s: &mut String) -> bool {
    let c = raven_model::renk(if s.is_empty() { "#ffffff" } else { s });
    let mut v = [(c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8];
    if ui.color_edit_button_srgb(&mut v).changed() {
        *s = format!("#{:02x}{:02x}{:02x}", v[0], v[1], v[2]);
        return true;
    }
    false
}

fn sayi(ui: &mut Ui, ad: &str, v: &mut f32, hiz: f64) -> bool {
    ui.label(egui::RichText::new(super::english_label(ad)).color(tema::SONUK));
    let d = ui.add(egui::DragValue::new(v).speed(hiz)).changed();
    ui.end_row();
    d
}

fn metin(ui: &mut Ui, ad: &str, v: &mut String) -> bool {
    ui.label(egui::RichText::new(super::english_label(ad)).color(tema::SONUK));
    let mut gorunen = if ad == "efekt adı" && v == "parilti" { super::english_label(v) } else { v.clone() };
    let d = ui.add(egui::TextEdit::singleline(&mut gorunen).desired_width(f32::INFINITY)).changed();
    if d { *v = gorunen; }
    ui.end_row();
    d
}

fn icerik_alanlari(ui: &mut Ui, i: &mut Icerik) -> bool {
    let mut d = false;
    match i {
        Icerik::Resim { kaynak, w, h } => {
            d |= metin(ui, "dosya", kaynak);
            d |= sayi(ui, "genişlik (0 = tam)", w, 2.0);
            d |= sayi(ui, "yükseklik (0 = tam)", h, 2.0);
        }
        Icerik::Video { kaynak, ofset, .. } => {
            d |= metin(ui, "video", kaynak);
            ui.label(egui::RichText::new("videonun saniyesi").color(tema::SONUK));
            d |= ui.add(egui::DragValue::new(ofset).speed(0.05).range(0.0..=100000.0)).changed();
            ui.end_row();
        }
        Icerik::Yazi { metin: m, font, boyut, renk, hiza, golge, .. } => {
            d |= ui.checkbox(golge, super::english_label("koyu kenarlık")).changed();
            ui.end_row();
            ui.label(egui::RichText::new(super::english_label("yazı")).color(tema::SONUK));
            d |= ui.add(egui::TextEdit::multiline(m).desired_rows(2).desired_width(f32::INFINITY)).changed();
            ui.end_row();
            ui.label(egui::RichText::new(super::english_label("yazı tipi")).color(tema::SONUK));
            egui::ComboBox::from_id_salt("font").selected_text(super::english_label(font.as_str())).show_ui(ui, |ui| {
                for f in ["segoe", "kalin", "ince", "georgia", "georgia-egik", "impact", "bahnschrift", "comic", "consolas"] {
                    d |= ui.selectable_value(font, f.to_string(), super::english_label(f)).changed();
                }
            });
            ui.end_row();
            d |= sayi(ui, "boyut", boyut, 1.0);
            ui.label(egui::RichText::new(super::english_label("renk / hiza")).color(tema::SONUK));
            ui.horizontal(|ui| {
                d |= renk_secici(ui, renk);
                for (h, ad) in [(Hiza::Sol, "sol"), (Hiza::Orta, "orta"), (Hiza::Sag, "sağ")] {
                    d |= ui.selectable_value(hiza, h, super::english_label(ad)).changed();
                }
            });
            ui.end_row();
        }
        Icerik::Duz { renk, .. } => {
            ui.label(egui::RichText::new("renk").color(tema::SONUK));
            d |= renk_secici(ui, renk);
            ui.end_row();
        }
        Icerik::Sekil { yol, dolgu, cizgi, kalinlik, .. } => {
            d |= metin(ui, "yol (SVG)", yol);
            ui.label(egui::RichText::new("dolgu / çizgi").color(tema::SONUK));
            ui.horizontal(|ui| {
                d |= renk_secici(ui, dolgu);
                d |= renk_secici(ui, cizgi);
            });
            ui.end_row();
            d |= sayi(ui, "çizgi kalınlığı", kalinlik, 0.2);
        }
        Icerik::Yagmur { guc } => d |= sayi(ui, "güç", guc, 0.02),
        Icerik::Toz { x, y, w, h } => {
            for (ad, v) in [("sol", x), ("üst", y), ("en", w), ("boy", h)] {
                d |= sayi(ui, ad, v, 2.0);
            }
        }
        Icerik::Su { y0, y1, genlik, .. } => {
            d |= sayi(ui, "su üst çizgisi", y0, 2.0);
            d |= sayi(ui, "su alt çizgisi", y1, 2.0);
            d |= sayi(ui, "dalga gücü", genlik, 0.1);
        }
        Icerik::Buhar { x, y, hx, hy, o0, o1, omur, guc, .. } => {
            for (ad, v, hiz) in [("x", x, 2.0), ("y", y, 2.0), ("yatay hız", hx, 0.5), ("dikey hız", hy, 0.5), ("ilk boy", o0, 0.01), ("son boy", o1, 0.01), ("ömür (sn)", omur, 0.2), ("güç", guc, 0.005)] {
                d |= sayi(ui, ad, v, hiz);
            }
        }
        Icerik::Kus { x, y, boy, hiz, .. } => {
            for (ad, v, h) in [("x", x, 4.0), ("y", y, 2.0), ("boy", boy, 0.01), ("hız", hiz, 0.5)] {
                d |= sayi(ui, ad, v, h);
            }
        }
        Icerik::Panorama { hiz, ufuk, olcek, .. } => {
            d |= sayi(ui, "kayma hızı", hiz, 1.0);
            d |= sayi(ui, "ufuk", ufuk, 2.0);
            d |= sayi(ui, "ölçek", olcek, 0.01);
        }
        Icerik::Betik { ad, ayar } => {
            d |= metin(ui, "sahne adı", ad);
            ui.label(egui::RichText::new("ayar (JSON)").color(tema::SONUK));
            let mut s = if ayar.is_null() { String::new() } else { ayar.to_string() };
            if ui.add(egui::TextEdit::multiline(&mut s).desired_rows(2).desired_width(f32::INFINITY).code_editor()).changed() {
                let yeni = if s.trim().is_empty() { Some(serde_json::Value::Null) } else { serde_json::from_str(&s).ok() };
                if let Some(v) = yeni {
                    *ayar = v;
                    d = true;
                }
            }
            ui.end_row();
        }
        Icerik::IkiPoz { a, b } => {
            d |= metin(ui, "birinci poz", a);
            d |= metin(ui, "ikinci poz", b);
        }
        Icerik::Dizi { kareler, fps, kip, .. } => {
            ui.label(format!("{} kare", kareler.len()));
            d |= ui.add(egui::DragValue::new(fps).range(1.0..=60.0).suffix(" kare/sn")).changed();
            d |= metin(ui, "kip (dongu, gitgel, bir)", kip);
        }
        Icerik::Agiz { zamanlar, fps, .. } => {
            ui.label(format!("{} konuşma aralığı", zamanlar.len()));
            d |= ui.add(egui::DragValue::new(fps).range(1.0..=60.0).suffix(" açılma/sn")).changed();
        }
        Icerik::Efekt { ad, deger, resim: _, w, h } => {
            d |= metin(ui, "efekt adı", ad);
            match raven_gpu::EFEKTLER.iter().find(|e| e.0 == ad.as_str()) {
                Some((_, _, ayarlar)) => {
                    if deger.len() < ayarlar.len() {
                        deger.extend(ayarlar[deger.len()..].iter().map(|a| a.1));
                    }
                    for (i, (etiket, _, alt, ust)) in ayarlar.iter().enumerate() {
                        ui.label(egui::RichText::new(super::english_label(etiket)).color(tema::SONUK));
                        d |= ui.add(egui::Slider::new(&mut deger[i], *alt..=*ust)).changed();
                        ui.end_row();
                    }
                }
                None => {
                    deger.resize(6, 0.0);
                    for (i, v) in deger.iter_mut().enumerate() {
                        d |= sayi(ui, &format!("ayar {}", i + 1), v, 0.05);
                    }
                }
            }
            d |= sayi(ui, "genişlik (0 = tam)", w, 2.0);
            d |= sayi(ui, "yükseklik (0 = tam)", h, 2.0);
        }
        Icerik::Grup { katmanlar } => {
            ui.label(egui::RichText::new("içinde").color(tema::SONUK));
            ui.label(format!("{} katman", katmanlar.len()));
            ui.end_row();
        }
    }
    d
}

fn davranis_adi(d: &Davranis) -> &'static str {
    match d {
        Davranis::Dalga { .. } => "sallanma",
        Davranis::Surukle { .. } => "sürüklenme",
        Davranis::Alev { .. } => "alev titremesi",
        Davranis::Akis { .. } => "akış",
        Davranis::Tren { .. } => "geçen tren",
        Davranis::Gir { .. } => "giriş",
        Davranis::Cik { .. } => "çıkış",
        Davranis::Hareket { .. } => "hazır hareket",
    }
}

fn ozellik_adi(o: Ozellik) -> &'static str {
    match o {
        Ozellik::X => "yatay",
        Ozellik::Y => "dikey",
        Ozellik::Olcek => "boyut",
        Ozellik::OlcekX => "en",
        Ozellik::OlcekY => "boy",
        Ozellik::Donme => "dönme",
        Ozellik::Opaklik => "saydamlık",
    }
}

/// Hareket listesi. Değiştiyse true.
fn davranislar(ui: &mut Ui, l: &mut Vec<Davranis>, genislik: f32) -> bool {
    let mut degisti = false;
    let mut sil = None;
    for (i, d) in l.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label(davranis_adi(d));
            if ui.small_button("kaldır").clicked() {
                sil = Some(i);
            }
        });
        egui::Grid::new(("davranis", i)).num_columns(4).show(ui, |ui| {
            let mut alan = |ui: &mut Ui, ad: &str, v: &mut f64, hiz: f64| {
                ui.label(egui::RichText::new(ad).color(tema::SONUK).size(11.5));
                degisti |= ui.add(egui::DragValue::new(v).speed(hiz).max_decimals(4)).changed();
            };
            match d {
                Davranis::Dalga { ozellik, genlik, hiz, .. } => {
                    ui.label(egui::RichText::new(ozellik_adi(*ozellik)).color(tema::CAM).size(11.5));
                    ui.end_row();
                    alan(ui, "genlik", genlik, 0.01);
                    alan(ui, "hız", hiz, 0.01);
                }
                Davranis::Alev { ozellik, genlik, hiz, .. } => {
                    ui.label(egui::RichText::new(ozellik_adi(*ozellik)).color(tema::CAM).size(11.5));
                    ui.end_row();
                    alan(ui, "genlik", genlik, 0.005);
                    alan(ui, "hız", hiz, 0.01);
                }
                Davranis::Surukle { ozellik, hiz, .. } => {
                    ui.label(egui::RichText::new(ozellik_adi(*ozellik)).color(tema::CAM).size(11.5));
                    ui.end_row();
                    alan(ui, "hız", hiz, 0.1);
                }
                Davranis::Akis { dx, dy, donem, .. } => {
                    alan(ui, "yatay", dx, 0.5);
                    alan(ui, "dikey", dy, 0.5);
                    ui.end_row();
                    alan(ui, "süre", donem, 0.05);
                }
                Davranis::Tren { hiz, bekle, .. } => {
                    alan(ui, "hız", hiz, 1.0);
                    alan(ui, "bekleme", bekle, 0.2);
                }
                Davranis::Gir { ad, t, sure } | Davranis::Cik { ad, t, sure } => {
                    ui.label(egui::RichText::new(ad.as_str()).color(tema::CAM).size(11.5));
                    ui.end_row();
                    alan(ui, "başlama", t, 0.05);
                    alan(ui, "süre (0 = hazır)", sure, 0.05);
                }
                Davranis::Hareket { ad, guc } => {
                    ui.label(egui::RichText::new(ad.as_str()).color(tema::CAM).size(11.5));
                    ui.end_row();
                    alan(ui, "güç", guc, 0.05);
                }
            }
            ui.end_row();
        });
    }
    if let Some(i) = sil {
        l.remove(i);
        degisti = true;
    }
    ui.menu_button("+ Add motion", |ui| {
        let w = genislik as f64;
        let hazir: [(&str, Davranis); 11] = [
            ("Giriş: alttan yükselsin", Davranis::Gir { ad: "yuksel".into(), t: 0.0, sure: 0.0 }),
            ("Giriş: patlayarak", Davranis::Gir { ad: "patla".into(), t: 0.0, sure: 0.0 }),
            ("Çıkış: sönsün", Davranis::Cik { ad: "belir".into(), t: 0.0, sure: 0.0 }),
            ("Ease in", Davranis::Hareket { ad: "yaklas".into(), guc: 1.0 }),
            ("Ease out", Davranis::Hareket { ad: "uzaklas".into(), guc: 1.0 }),
            ("Nefes (büyüyüp küçülme)", Davranis::Dalga { ozellik: Ozellik::Olcek, genlik: 0.02, hiz: 1.6, faz: 0.0, pencere: None }),
            ("Sallanma (dönerek)", Davranis::Dalga { ozellik: Ozellik::Donme, genlik: 3.0, hiz: 2.0, faz: 0.0, pencere: None }),
            ("Süzülme (yukarı aşağı)", Davranis::Dalga { ozellik: Ozellik::Y, genlik: 12.0, hiz: 1.4, faz: 0.0, pencere: None }),
            ("Alev titremesi", Davranis::Alev { ozellik: Ozellik::Opaklik, genlik: 0.4, hiz: 1.0, i: 0.0 }),
            ("Yana sürüklenme", Davranis::Surukle { ozellik: Ozellik::X, hiz: w / 60.0, en_cok: 0.0 }),
            ("Akan su", Davranis::Akis { dx: 12.0, dy: 34.0, donem: 1.5, faz: 0.0 }),
        ];
        for (ad, d) in hazir {
            if ui.button(ad).clicked() {
                l.push(d);
                degisti = true;
                ui.close();
            }
        }
    });
    degisti
}

pub fn ozellik_paneli(d: &mut Duzenleyici, ui: &mut Ui) {
    let t = d.anahtar_saati();
    let genislik = d.c.proje.genislik as f32;
    if let Some(k) = d.katman() {
        let mut yeni: Katman = k.clone();
        let mut degisti = false;
        ui.add_space(4.0);
        degisti |= ui.add(egui::TextEdit::singleline(&mut yeni.ad).font(tema::kalin(14.0)).desired_width(f32::INFINITY)).changed();
        ui.label(egui::RichText::new(format!("{} · {}", tur_adi(&yeni.icerik), yeni.id)).color(tema::SONUK).size(11.5));
        ui.add_space(6.0);
        egui::Grid::new("donusum").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
            degisti |= anim_satiri(ui, "yatay", &mut yeni.x, t, 1.0);
            degisti |= anim_satiri(ui, "dikey", &mut yeni.y, t, 1.0);
            degisti |= anim_satiri(ui, "en ölçeği", &mut yeni.olcek_x, t, 0.005);
            degisti |= anim_satiri(ui, "boy ölçeği", &mut yeni.olcek_y, t, 0.005);
            degisti |= anim_satiri(ui, "dönme", &mut yeni.donme, t, 0.3);
            degisti |= anim_satiri(ui, "saydamlık", &mut yeni.opaklik, t, 0.005);
            ui.label(egui::RichText::new(super::english_label("merkez")).color(tema::SONUK));
            ui.horizontal(|ui| {
                degisti |= ui.add(egui::DragValue::new(&mut yeni.merkez[0]).speed(2.0)).changed();
                degisti |= ui.add(egui::DragValue::new(&mut yeni.merkez[1]).speed(2.0)).changed();
            });
            ui.end_row();
            ui.label(egui::RichText::new(super::english_label("karışım")).color(tema::SONUK));
            egui::ComboBox::from_id_salt("karisim").selected_text(super::english_label(karisim_adi(yeni.karisim))).show_ui(ui, |ui| {
                for k in [Karisim::Normal, Karisim::Ekran, Karisim::Carp, Karisim::Ekle] {
                    degisti |= ui.selectable_value(&mut yeni.karisim, k, super::english_label(karisim_adi(k))).changed();
                }
            });
            ui.end_row();
            ui.label(egui::RichText::new(super::english_label("kamera")).color(tema::SONUK));
            degisti |= ui.checkbox(&mut yeni.ekran, "pin to screen").changed();
            ui.end_row();
        });
        ui.add_space(8.0);
        tema::baslik(ui, "CONTENT");
        egui::Grid::new("icerik").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| degisti |= icerik_alanlari(ui, &mut yeni.icerik));
        ui.add_space(8.0);
        tema::baslik(ui, "MOTION");
        degisti |= davranislar(ui, &mut yeni.davranislar, genislik);
        if degisti {
            d.degisecek();
            if let Some(k) = d.katman_mut() {
                *k = yeni;
            }
        }
        return;
    }
    // Katman seçili değil: sahne ve kamera.
    let Some(s) = d.sahne() else { return };
    let mut yeni: Sahne = s.clone();
    let mut degisti = false;
    ui.add_space(4.0);
    degisti |= ui.add(egui::TextEdit::singleline(&mut yeni.ad).font(tema::kalin(14.0)).desired_width(f32::INFINITY)).changed();
    egui::Grid::new("sahne").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
            for (ad, v, alt) in [("start", &mut yeni.bas, 0.0), ("duration", &mut yeni.sure, 0.2), ("transition", &mut yeni.gecis, 0.0)] {
            ui.label(egui::RichText::new(ad).color(tema::SONUK));
            degisti |= ui.add(egui::DragValue::new(v).speed(0.05).range(alt..=100000.0).suffix(" s")).changed();
            ui.end_row();
        }
    });
    ui.add_space(8.0);
    tema::baslik(ui, "CAMERA");
    match &mut yeni.kamera {
        None => {
            ui.horizontal_wrapped(|ui| {
                if ui.button("Slow zoom in").clicked() {
                    let yakinlik = Anim::Anahtarlar(vec![Anahtar { t: yeni.kayma, d: 1.0, e: Yumusatma::Yumusak }, Anahtar { t: yeni.kayma + yeni.sure, d: 1.12, e: Yumusatma::Dogrusal }]);
                    yeni.kamera = Some(Kamera { yakinlik, ..Kamera::default() });
                    degisti = true;
                }
                if ui.button("Handheld camera").clicked() {
                    let davranislar = vec![
                        Davranis::Dalga { ozellik: Ozellik::X, genlik: 4.0, hiz: 1.3, faz: 0.0, pencere: None },
                        Davranis::Dalga { ozellik: Ozellik::Y, genlik: 3.0, hiz: 2.1, faz: 1.0, pencere: None },
                    ];
                    yeni.kamera = Some(Kamera { carpan: 1.02, davranislar, ..Kamera::default() });
                    degisti = true;
                }
            });
        }
        Some(k) => {
            egui::Grid::new("kamera").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                degisti |= anim_satiri(ui, "zoom", &mut k.yakinlik, t, 0.003);
                degisti |= anim_satiri(ui, "horizontal", &mut k.x, t, 1.0);
                degisti |= anim_satiri(ui, "vertical", &mut k.y, t, 1.0);
            });
            if !k.yol.is_empty() {
                ui.label(egui::RichText::new(format!("{}-stop camera path, {} s per stop", k.yol.len(), k.adim)).color(tema::SONUK).size(11.5));
            }
            degisti |= davranislar(ui, &mut k.davranislar, genislik);
            if ui.button("Remove camera").clicked() {
                yeni.kamera = None;
                degisti = true;
            }
        }
    }
    if degisti {
        d.degisecek();
        let i = d.secili_sahne;
        d.c.proje.sahneler[i] = yeni;
    }
    ui.add_space(10.0);
    ui.separator();
    tema::baslik(ui, "SHORTCUTS");
    for s in ["Space: play / pause", "← →: frame, Shift for seconds", "I / O: mark range start and end", "N: add a note here", "Ctrl+wheel: scale selected layer", "Alt+wheel: rotate", "Ctrl+Z: undo, Ctrl+D: duplicate"] {
        ui.label(egui::RichText::new(s).color(tema::SONUK).size(11.5));
    }
}

fn karisim_adi(k: Karisim) -> &'static str {
    match k {
        Karisim::Normal => "normal",
        Karisim::Ekran => "ekran (ışık)",
        Karisim::Carp => "çarp (gölge)",
        Karisim::Ekle => "ekle (parlak)",
    }
}
