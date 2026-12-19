//! Altyazı paneli: `panel(ui, durum)` Raven'ın sekmesine ya da örnek programa takılır.
//! Panel görünmezken çizim yapmaz, çalmayı durdurur; arka plan işi ayrı iş parçacığında döner.
//! Sonuç listesindeki metin düzenlenebilir; seçili satır özgün dosyadan `raven_ses::SesMotoru` ile çalınır.

use crate::bicim;
use crate::bolme::Satir;
use crate::isler::{self, IsCikti, IsGirdi, IsKolu};
use crate::model::{Ayar, MODELLER};
use crate::tema::{self, PanelTema};
use egui::{CornerRadius, RichText, Stroke};
use raven_model::{SesIzi, SesKlip};
use raven_ses::SesMotoru;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

pub struct AltyaziDurumu {
    pub dosya_metni: String,
    pub model: String,
    pub dil: String,
    pub ipucu: String,
    pub ilerleme: f64,
    pub satirlar: Vec<Satir>,
    pub sure: f64,
    pub sonuc_dil: Option<String>,
    pub sonuc_model: String,
    pub cikti_klasoru: String,
    pub secili: Option<usize>,
    pub oynuyor: bool,
    pub oynayan: Option<usize>,
    oynayan_son: f64,
    pub ses: Option<SesMotoru>,
    pub ses_hatasi: Option<String>,
    pub is: Option<IsKolu>,
    pub mesaj: Option<String>,
    pub hata: Option<String>,
}

impl AltyaziDurumu {
    pub fn yeni() -> Self {
        AltyaziDurumu {
            dosya_metni: String::new(),
            model: crate::model::VARSAYILAN_MODEL.into(),
            dil: crate::model::VARSAYILAN_DIL.into(),
            ipucu: String::new(),
            ilerleme: 0.0,
            satirlar: Vec::new(),
            sure: 0.0,
            sonuc_dil: None,
            sonuc_model: crate::model::VARSAYILAN_MODEL.into(),
            cikti_klasoru: String::new(),
            secili: None,
            oynuyor: false,
            oynayan: None,
            oynayan_son: 0.0,
            ses: None,
            ses_hatasi: None,
            is: None,
            mesaj: None,
            hata: None,
        }
    }

    pub fn mesgul(&self) -> bool {
        self.is.is_some()
    }

    pub fn ayar(&self) -> Ayar {
        Ayar { model: self.model.clone(), dil: self.dil.clone(), ipucu: self.ipucu.clone() }
    }

    /// "Yazıya çevir": doğrular ve arka plan işini başlatır.
    pub fn basla(&mut self, ctx: &egui::Context) {
        if self.is.is_some() {
            return;
        }
        let yol = PathBuf::from(self.dosya_metni.trim());
        if self.dosya_metni.trim().is_empty() {
            self.hata = Some("önce bir video ya da ses dosyası seç (yol yaz ya da sürükle)".into());
            return;
        }
        if !yol.is_file() {
            self.hata = Some(format!("dosya yok: {}", yol.display()));
            return;
        }
        if !MODELLER.contains(&self.model.as_str()) {
            self.hata = Some(format!("bilinmeyen model: {}. Seçenekler: {}", self.model, MODELLER.join(", ")));
            return;
        }
        let kaynak_klasor = yol
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        if self.cikti_klasoru.trim().is_empty() {
            self.cikti_klasoru = kaynak_klasor.display().to_string();
        }
        self.calma_durdur();
        self.hata = None;
        self.mesaj = None;
        self.ilerleme = 0.0;
        self.satirlar.clear();
        self.secili = None;
        let kol = isler::basla(IsGirdi { dosya: yol, ayar: self.ayar() });
        kol.ctx_koy(ctx.clone());
        self.is = Some(kol);
    }

    fn ise_uygula(&mut self, s: IsCikti) {
        let sure = if s.sonuc.sure > 0.0 {
            s.sonuc.sure
        } else {
            s.satirlar.last().map_or(0.0, |x| x.son)
        };
        self.sure = sure;
        self.sonuc_dil = s.sonuc.dil.clone();
        self.sonuc_model = s.sonuc.model.clone();
        self.satirlar = s.satirlar;
        self.secili = if self.satirlar.is_empty() { None } else { Some(0) };
        self.ilerleme = 100.0;
        self.hata = None;
        self.mesaj = Some(format!(
            "{} satır, {:.2} sn, model {}, dil {}",
            self.satirlar.len(),
            sure,
            self.sonuc_model,
            self.sonuc_dil.as_deref().unwrap_or("?")
        ));
    }

    pub fn calma_durdur(&mut self) {
        if self.oynuyor {
            if let Some(m) = &mut self.ses {
                m.durdur();
            }
            self.oynuyor = false;
        }
        self.oynayan = None;
    }

    /// Seçili satırı özgün dosyadan `bas..son` aralığında çalar; aynı satır çalıyorsa durdurur.
    pub fn satir_oynat(&mut self, i: usize) {
        if self.oynuyor && self.oynayan == Some(i) {
            self.calma_durdur();
            return;
        }
        let Some(satir) = self.satirlar.get(i) else {
            self.hata = Some("çalınacak satır yok".into());
            return;
        };
        let yol = PathBuf::from(self.dosya_metni.trim());
        if !yol.is_file() {
            self.hata = Some(format!("ses kaynağı yok: {}", yol.display()));
            return;
        }
        let (bas, son) = (satir.bas.max(0.0), satir.son.max(satir.bas.max(0.0) + 0.01));
        self.calma_durdur();
        if self.ses.as_ref().is_some_and(|m| m.bayat()) {
            self.ses = None;
        }
        if self.ses.is_none() {
            match SesMotoru::yeni() {
                Ok(m) => self.ses = Some(m),
                Err(e) => {
                    self.ses_hatasi = Some(format!("çalma motoru açılamadı: {e:#}"));
                    return;
                }
            }
        }
        let toplam = raven_ses::sure(&yol).unwrap_or(son).max(son);
        let iz = SesIzi {
            ad: "altyazı".into(),
            seviye: 1.0,
            sessiz: false,
            klipler: vec![SesKlip {
                kaynak: "altyazi_kaynak".into(),
                bas: 0.0,
                sure: toplam,
                ofset: 0.0,
                seviye: 1.0,
                giris: 0.0,
                cikis: 0.0,
                dongu: false,
            }],
        };
        let coz_yol = yol.clone();
        let coz: raven_ses::Cozucu = Arc::new(move |ad: &str| if ad == "altyazi_kaynak" { Some(coz_yol.clone()) } else { None });
        if let Some(m) = &mut self.ses {
            m.yukle(vec![iz], coz);
            m.oynat(bas);
        }
        self.oynuyor = true;
        self.oynayan = Some(i);
        self.oynayan_son = son;
        self.secili = Some(i);
        self.ses_hatasi = None;
        self.hata = None;
    }

    fn calma_guncelle(&mut self, ctx: &egui::Context) {
        if !self.oynuyor {
            return;
        }
        let durum = self.ses.as_ref().map(|m| (m.konum(), m.bayat()));
        match durum {
            Some((_, true)) => {
                self.calma_durdur();
                self.ses_hatasi = Some("ses aygıtı değişti; oynatınca yeniden açılır".into());
            }
            Some((konum, false)) => {
                if konum >= self.oynayan_son - 0.01 {
                    self.calma_durdur();
                } else {
                    ctx.request_repaint_after(Duration::from_millis(30));
                }
            }
            None => self.calma_durdur(),
        }
    }

    fn kaynak_stem(&self) -> String {
        Path::new(self.dosya_metni.trim())
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("altyazi")
            .to_string()
    }

    fn hedef_klasor(&self) -> PathBuf {
        let yazi = self.cikti_klasoru.trim();
        if !yazi.is_empty() {
            return PathBuf::from(yazi);
        }
        Path::new(self.dosya_metni.trim())
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    }

    pub fn disa_aktar(&mut self, bicim_adi: &str) {
        if self.satirlar.is_empty() {
            self.hata = Some("dışa aktarılacak satır yok".into());
            return;
        }
        let klasor = self.hedef_klasor();
        if let Err(e) = std::fs::create_dir_all(&klasor) {
            self.hata = Some(format!("çıktı klasörü açılamadı: {} ({e})", klasor.display()));
            return;
        }
        let icerik = match bicim_adi {
            "srt" => bicim::srt_yaz(&self.satirlar),
            "vtt" => bicim::vtt_yaz(&self.satirlar),
            "json" => bicim::json_yaz(&self.satirlar, self.sure, self.sonuc_dil.as_deref(), &self.sonuc_model),
            baska => {
                self.hata = Some(format!("bilinmeyen biçim: {baska}"));
                return;
            }
        };
        let hedef = klasor.join(format!("{}.{bicim_adi}", self.kaynak_stem()));
        if hedef == PathBuf::from(self.dosya_metni.trim()) {
            self.hata = Some(format!("çıktı kaynağın üstüne yazılamaz: {}", hedef.display()));
            return;
        }
        match std::fs::write(&hedef, icerik.as_bytes()) {
            Ok(()) => {
                self.hata = None;
                self.mesaj = Some(format!("dışa aktarıldı: {} ({} bayt)", hedef.display(), icerik.len()));
            }
            Err(e) => self.hata = Some(format!("yazılamadı: {} ({e})", hedef.display())),
        }
    }
}

/// Dosya yöneticisinde klasör açar.
pub fn klasor_ac(yol: &Path) {
    if std::fs::create_dir_all(yol).is_err() {
        return;
    }
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(yol).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = std::process::Command::new("xdg-open").arg(yol).spawn();
    }
}

/// Altyazı paneli. Panel görünmezse hemen döner; çizim yapmaz, çalmayı durdurur.
pub fn panel(ui: &mut egui::Ui, durum: &mut AltyaziDurumu) {
    panel_temali(ui, durum, &PanelTema::VARSAYILAN);
}

/// Altyazı paneli; renkler ve boşluklar dışarıdan verilen temadan gelir.
pub fn panel_temali(ui: &mut egui::Ui, durum: &mut AltyaziDurumu, pt: &PanelTema) {
    if !ui.is_visible() {
        durum.calma_durdur();
        return;
    }
    let ctx = ui.ctx().clone();

    // Sürükle-bırak dosya.
    let birakilan: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
    if !birakilan.is_empty() {
        ctx.input_mut(|i| i.raw.dropped_files.clear());
        if let Some(p) = birakilan.into_iter().find(|p| p.is_file()) {
            durum.dosya_metni = p.display().to_string();
            durum.cikti_klasoru.clear();
            durum.mesaj = Some(format!("dosya seçildi: {}", p.file_name().and_then(|s| s.to_str()).unwrap_or("?")));
            durum.hata = None;
        }
    }

    // Arka plan işini yokla.
    let biten = if let Some(kol) = durum.is.as_ref() {
        kol.ctx_koy(ctx.clone());
        durum.ilerleme = kol.ilerleme();
        if !kol.calisiyor() { Some((kol.hata_al(), kol.sonuc_al())) } else { None }
    } else {
        None
    };
    if let Some((hata, sonuc)) = biten {
        durum.is = None;
        if let Some(h) = hata {
            durum.mesaj = None;
            durum.hata = Some(h);
        } else if let Some(s) = sonuc {
            durum.ise_uygula(s);
        }
    }

    durum.calma_guncelle(&ctx);

    ui.push_id("raven_altyazi", |ui| {
    egui::Frame::new().fill(pt.panel).inner_margin(pt.bosluk).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Altyazı").font(tema::kalin(15.0)).color(pt.yazi));
            ui.label(RichText::new("konuşmadan kelime zamanlı yazı · SRT / VTT / JSON").font(tema::font(11.0)).color(pt.sonuk));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if durum.mesgul() {
                    ui.spinner();
                    ui.label(RichText::new(format!("yazıya çevriliyor %{:.0}", durum.ilerleme)).color(pt.sonuk));
                }
            });
        });
        ui.separator();

        // Dosya satırı.
        ui.horizontal(|ui| {
            ui.label(RichText::new("Dosya").color(pt.sonuk));
            let en = (ui.available_width() - 96.0).max(120.0);
            ui.add(egui::TextEdit::singleline(&mut durum.dosya_metni).hint_text("video ya da ses dosyası yolu (sürükleyip bırak da olur)").desired_width(en));
            if ui.add_enabled(!durum.mesgul(), egui::Button::new("Yazıya çevir")).clicked() {
                durum.basla(&ctx);
            }
        });

        // Model, dil, ipucu.
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Model").color(pt.sonuk));
            egui::ComboBox::from_id_salt("altyazi_model").selected_text(durum.model.clone()).width(92.0).show_ui(ui, |ui| {
                for m in MODELLER {
                    ui.selectable_value(&mut durum.model, m.to_string(), m);
                }
            });
            ui.label(RichText::new("Dil").color(pt.sonuk));
            ui.add_enabled(!durum.mesgul(), egui::TextEdit::singleline(&mut durum.dil).desired_width(48.0));
            ui.label(RichText::new("İpucu kelimeler").color(pt.sonuk));
            ui.add_enabled(!durum.mesgul(), egui::TextEdit::singleline(&mut durum.ipucu).hint_text("Lukaku, Gianniotis").desired_width(260.0));
        });

        if durum.mesgul() {
            ui.add(egui::ProgressBar::new((durum.ilerleme / 100.0).clamp(0.0, 1.0) as f32).desired_width(ui.available_width()).show_percentage());
        }

        if let (Some(h), Some(m)) = (&durum.hata, &durum.mesaj) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(h).color(pt.hata));
                ui.label(RichText::new("·").color(pt.sonuk));
                ui.label(RichText::new(m).color(pt.cam));
            });
        } else if let Some(h) = &durum.hata {
            ui.label(RichText::new(h).color(pt.hata));
        } else if let Some(m) = &durum.mesaj {
            ui.label(RichText::new(m).color(pt.cam));
        }
        if let Some(h) = &durum.ses_hatasi {
            ui.label(RichText::new(h).color(pt.uyari));
        }

        if durum.satirlar.is_empty() {
            if !durum.mesgul() {
                egui::Frame::new().fill(pt.kart).stroke(Stroke::new(1.0, pt.cizgi)).corner_radius(CornerRadius::same(pt.kose)).inner_margin(12).show(ui, |ui| {
                    ui.label(RichText::new("Video ya da ses dosyasını sürükleyip bırak").color(pt.yazi).strong());
                    ui.label(
                        RichText::new("ya da yukarıdaki kutuya yolu yazıp Yazıya çevir'e bas. İlk çalıştırmada model indirilebilir; Python ve faster-whisper kurulu olmalı (pip install faster-whisper).")
                            .font(tema::font(10.5))
                            .color(pt.sonuk),
                    );
                });
            }
            return;
        }

        // Çalma durumu.
        ui.horizontal_wrapped(|ui| {
            let durum_yazi = if durum.oynuyor {
                format!("satır çalınıyor ({})", bicim::kisa_zaman(durum.satirlar.get(durum.oynayan.unwrap_or(0)).map_or(0.0, |s| s.bas)))
            } else {
                format!(
                    "{} satır, {:.2} sn, model {}, dil {}",
                    durum.satirlar.len(),
                    durum.sure,
                    durum.sonuc_model,
                    durum.sonuc_dil.as_deref().unwrap_or("?")
                )
            };
            ui.label(RichText::new(durum_yazi).color(pt.sonuk));
            if durum.oynuyor && ui.button("Durdur").clicked() {
                durum.calma_durdur();
            }
        });

        // Dışa aktarma.
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Çıktı klasörü").color(pt.sonuk));
            ui.add(egui::TextEdit::singleline(&mut durum.cikti_klasoru).hint_text("dosyanın yanı").desired_width(220.0));
            let etkin = !durum.mesgul() && !durum.satirlar.is_empty();
            if ui.add_enabled(etkin, egui::Button::new("SRT")).clicked() {
                durum.disa_aktar("srt");
            }
            if ui.add_enabled(etkin, egui::Button::new("VTT")).clicked() {
                durum.disa_aktar("vtt");
            }
            if ui.add_enabled(etkin, egui::Button::new("JSON")).clicked() {
                durum.disa_aktar("json");
            }
            if ui.add_enabled(!durum.cikti_klasoru.trim().is_empty(), egui::Button::new("Klasörü aç")).clicked() {
                let k = durum.hedef_klasor();
                klasor_ac(&k);
            }
        });
        ui.label(RichText::new("Satır metni düzenlenebilir; satırı çalmak için Oynat'a bas. İki satırı ayırmak için Enter.").font(tema::font(9.5)).color(pt.sonuk));

        ui.separator();
        let oynayan = if durum.oynuyor { durum.oynayan } else { None };
        let secili = durum.secili;
        let mut oynat: Option<usize> = None;
        let mut sec: Option<usize> = None;
        egui::ScrollArea::vertical().id_salt("altyazi_satirlar").auto_shrink([false, false]).show(ui, |ui| {
            for (i, satir) in durum.satirlar.iter_mut().enumerate() {
                let secili_mi = secili == Some(i);
                let cerceve_rengi = if oynayan == Some(i) { pt.mor } else if secili_mi { pt.cizgi } else { pt.kart };
                ui.push_id(("altyazi_satir", i), |ui| {
                egui::Frame::new().fill(pt.kart)
                    .stroke(Stroke::new(if secili_mi || oynayan == Some(i) { 1.5 } else { 1.0 }, cerceve_rengi))
                    .corner_radius(CornerRadius::same(pt.kose))
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let etiket = if oynayan == Some(i) { "Durdur" } else { "Oynat" };
                            if ui.button(etiket).clicked() {
                                oynat = Some(i);
                            }
                            ui.label(
                                RichText::new(format!("{} - {}", bicim::kisa_zaman(satir.bas), bicim::kisa_zaman(satir.son)))
                                    .font(tema::font(10.5))
                                    .color(pt.sonuk),
                            );
                            ui.label(RichText::new(format!("#{}", i + 1)).font(tema::font(10.0)).color(pt.sonuk));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(egui::Button::new("Çal").small()).clicked() {
                                    sec = Some(i);
                                }
                            });
                        });
                        let satir_sayisi = if satir.metin.contains('\n') { satir.metin.lines().count().clamp(1, 2) } else { 1 };
                        let en = ui.available_width().max(40.0);
                        let yanit = ui.add(
                            egui::TextEdit::multiline(&mut satir.metin)
                                .desired_rows(satir_sayisi)
                                .desired_width(en)
                                .hint_text("satır metni"),
                        );
                        if yanit.clicked() || yanit.has_focus() {
                            sec = Some(i);
                        }
                    });
                });
                ui.add_space(2.0);
            }
        });
        if let Some(i) = sec {
            durum.secili = Some(i);
        }
        if let Some(i) = oynat {
            durum.satir_oynat(i);
        }
    });
    });
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn gizliyken_bosta_repaint_istemez() {
        let ctx = egui::Context::default();
        let mut durum = AltyaziDurumu::yeni();
        let girdi = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(920.0, 760.0))),
            ..Default::default()
        };
        let girdi2 = girdi.clone();
        let mut cikti = ctx.run_ui(girdi, |ui| panel(ui, &mut durum));
        cikti.textures_delta.clear();
        assert!(!cikti.shapes.is_empty(), "panel başsız karede çizim üretmeli");
        for _ in 0..4 {
            let mut bos = ctx.run_ui(girdi2.clone(), |_ui| {});
            bos.textures_delta.clear();
        }
        std::thread::sleep(std::time::Duration::from_millis(60));
        assert!(!ctx.has_requested_repaint(), "başsız kare sonrası boşta repaint istendi: {:?}", ctx.repaint_causes());
    }

    fn ornek_durum() -> AltyaziDurumu {
        let mut d = AltyaziDurumu::yeni();
        d.dosya_metni = "C:/RavenIs/yz/test_veri/projeler/Kasimpasa/mac_dikey.mp4".into();
        d.cikti_klasoru = "C:/RavenIs/yz/test_veri/projeler/Kasimpasa".into();
        d.dil = "tr".into();
        d.ipucu = "Lukaku, Gianniotis".into();
        d.sure = 11.8;
        d.sonuc_dil = Some("tr".into());
        d.sonuc_model = "small".into();
        d.satirlar = vec![
            Satir { bas: 0.0, son: 2.4, metin: "Kaleci Gianniotis topu kornere çeldi.".into(), kelimeler: Vec::new() },
            Satir { bas: 2.4, son: 4.8, metin: "Lukaku ceza sahası içinde topla buluştu.".into(), kelimeler: Vec::new() },
            Satir { bas: 4.8, son: 7.0, metin: "Vuruşu az farkla auta gitti.".into(), kelimeler: Vec::new() },
            Satir { bas: 7.0, son: 9.4, metin: "Maçın ilk yarısı golsüz tamamlandı.".into(), kelimeler: Vec::new() },
            Satir { bas: 9.4, son: 11.8, metin: "İkinci yarı birazdan başlıyor.".into(), kelimeler: Vec::new() },
        ];
        d.secili = Some(0);
        d
    }

    #[test]
    fn bas_i_ekran_goruntusu() {
        let Some(dir) = std::env::var_os("RAVEN_EKRAN_DIR") else { return; };
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::Vec2::new(920.0, 760.0))
            .with_pixels_per_point(1.0)
            .with_accessibility_check(false)
            .wgpu()
            .with_context_setup(tema::kur)
            .build_ui_state(|ui, durum: &mut AltyaziDurumu| panel(ui, durum), ornek_durum());
        harness.run_steps(2);
        let img = harness.render().expect("wgpu headless render");
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).expect("ekran klasörü");
        let hedef = dir.join("altyazi.png");
        img.save(&hedef).expect("PNG yazılamadı");
        assert!(hedef.is_file());
    }
}
