//! Kısa komut dili: bir satır bir iş. Yapay zekâ projeyi betikle baştan kurmaz, bu satırlarla parça parça
//! düzenler. Aynı kimlik yeniden yazılırsa katman güncellenir. Hepsi birden uygulanır; biri hatalıysa hiçbiri.

use anyhow::{Context, Result, anyhow, bail};
use raven_model::dizin::video_boyutu;
use raven_model::{Anahtar, Anim, Bagli, Davranis, Hiza, Icerik, Karisim, Katman, Proje, Sahne, SesIzi, SesKlip, YaziEk, Yumusatma};
use raven_sahne::EFEKTLER;
use std::path::{Path, PathBuf};

pub const YARDIM: &str = "Her satır bir iş. Aynı kimlik tekrar yazılırsa güncellenir. # ile başlayan satır atlanır.
sahne <id> [süre] [gecis=0.5] [kamera=yaklas|uzaklas|sola|saga|yok] [ad=\"..\"] [once=<id>|sonra=<id>]
  (yeni sahne sona eklenir; süre değişince sonrakiler ve sesleri kayar)
arka <sahne> <resim|#renk> [hareket=..]            tam ekran zemin
zemin <sahne> <resim> [yakin=0.0..1.0]             tam kaplayan arka plan, süre boyunca %2,5 yavaş yakınlaşma
koy <sahne>/<id> <poz>[,<poz>...] [yer=sol|orta|sag|0..1] [derin=0..1] [t=a:b] [gir=..] [ayna] [golge=yok] [boy=]
  haritaya göre ayak hizalı karakter; gölge ayrı katman
resim|video <sahne>/<id> <dosya> [en= boy=]        dosya proje içine kopyalanır
yazi <sahne>/<id> \"metin\\nikinci satır\" [stil=baslik|alt|vurgu|not] [boyut= renk= hiza= font=dosya.ttf]
  [cizgi=#renk kalinlik= dusus= vurgu=#renk (metinde *kelime* vurgulanır)]
altyazi <kelimeler.json> [bas= boyut= y= font= renk= vurgu= cizgi= kalinlik= dusus= harf=]   karaoke altyazı, bütün sahnelere
renk <sahne>/<id> #rrggbb [en= boy=]
sekil <sahne>/<id> \"M0 0 L100 0\" [dolgu= cizgi= kalinlik= ciz=0:0,1:1]
efekt <sahne>/<id> parilti|renk|dalga|ates|huzme [guc= esik= ...]
yagmur <sahne>/<id> [guc=]   |  toz <sahne>/<id>
dizi <sahne>/<id> <önek|a.png,b.png,..> [fps=8] [kip=dongu|gitgel|bir] [en= boy=]   kare dizisi (önek_1, önek_2 ...; hazır efekt dizisi de bu)
yuruyen <sahne>/<id> <kim> [fps=8] [en= boy=]   4 pozlu yürüme/koşu döngüsü (kim_kosA, C, B, D)
agiz <sahne>/<id> <kapali.png> <acik.png> <kelimeler.json> [fps=12] [bas=sn]   konuşan ağız (kelime aralıklarında açılıp kapanır)
bagla <sahne>/<id> <sahne>/<hedef> [dx=0] [dy=0]   elde tutulan nesne: konumu hedefi izler  |  bagla <sahne>/<id> yok
mac <sahne>/<id> saha|kale|kafa|serit <veri.json | {json}>   maç motoru (veri biçimi RavenStudio/MAC.md)
<sahne>/<id> anahtar=değer...                      var olan katmanı değiştir
veri <sahne>/<id> <yol> <değer|sil>                 maç verisinde TEK alanı düzelt (veri g1/saha oyuncular.baris.cevrim 2.6)
ornek \"Proje adı\" [sahne]                           eski videoyu örnek almak için kısa döküm (değiştirmez)
Ortak: x= y= (nesnenin ORTASI; piksel ya da %) olcek= donme= opaklik= sira=ust|alt|<n> gizle goster
  gir=belir|yuksel|in|soldan|sagdan|patla|buyu[@başlama][:süre]  cik=belir|asagi|yukari|sola|saga|kucul[@t][:süre]
  hareket=yaklas|uzaklas|sola|saga|yukari|asagi|nefes|suzul|salla|titre[:güç]   (gir/cik/hareket=yok kaldırır)
  Anahtar kare: x=0:100,2:300  (saniye:değer, sahne saati)
ses <iz> <dosya> [bas=sn|<sahne>|<sahne>+1.5] [sure= seviye= giris= cikis= ofset= dongu]
ses <iz> <no> anahtar=değer...                     klibi değiştir
sil <sahne> | sil <sahne>/<id> | sil ses:<iz>/<no>
kopya <sahne> <yeni> [once=|sonra=]                |  al \"Proje adı\" <sahne> [yeni]   (eski işten sahne al)
proje [ad= arka=#rrggbb fps=]";

/// Dış dünyadan gerekenler.
pub struct Dis<'a> {
    pub dizin: &'a Path,
    /// Proje adından dosya yolu (`al` için).
    pub proje_bul: &'a dyn Fn(&str) -> Option<PathBuf>,
}

#[derive(Default, Debug)]
pub struct Sonuc {
    pub islem: usize,
    pub notlar: Vec<String>,
    /// Değişen sahneler (kimlik).
    pub dokunulan: Vec<String>,
    /// Yalnız okuyan komut sayısı (`ornek`); hepsi buysa proje yazılmaz.
    pub okuma: usize,
}

impl Sonuc {
    pub(crate) fn dokun(&mut self, id: &str) {
        if !self.dokunulan.iter().any(|d| d == id) {
            self.dokunulan.push(id.to_string());
        }
    }

    /// Değişen sahnelerin zaman aralığı.
    pub fn aralik(&self, p: &Proje) -> Option<(f64, f64)> {
        p.sahneler.iter().filter(|s| self.dokunulan.contains(&s.id)).fold(None, |a, s| {
            let (b, e) = (s.bas, s.bas + s.sure);
            Some(a.map_or((b, e), |(x, y): (f64, f64)| (x.min(b), y.max(e))))
        })
    }

    /// Kısa yanıt: yalnız değişen sahneler.
    pub fn metin(&self, p: &Proje) -> String {
        if self.okuma == self.islem {
            return self.notlar.join("
");
        }
        let mut s = format!("{} işlem kaydedildi. Video {:.1} sn, {} sahne.\n", self.islem, p.sure(), p.sahneler.len());
        for sc in p.sahneler.iter().filter(|x| self.dokunulan.contains(&x.id)).take(12) {
            let katmanlar: Vec<String> = sc.katmanlar.iter().map(|k| format!("{}({})", k.id, tur(&k.icerik))).collect();
            s += &format!("{} {:.1}-{:.1}: {}\n", sc.id, sc.bas, sc.bas + sc.sure, katmanlar.join(" "));
        }
        for n in &self.notlar {
            s += n;
            s.push('\n');
        }
        s
    }
}

fn tur(i: &Icerik) -> &'static str {
    match i {
        Icerik::Resim { .. } => "resim",
        Icerik::IkiPoz { .. } => "ikipoz",
        Icerik::Dizi { .. } => "dizi",
        Icerik::Agiz { .. } => "agiz",
        Icerik::Duz { .. } => "renk",
        Icerik::Video { .. } => "video",
        Icerik::Sekil { .. } => "sekil",
        Icerik::Yazi { .. } => "yazi",
        Icerik::Panorama { .. } => "panorama",
        Icerik::Su { .. } => "su",
        Icerik::Yagmur { .. } => "yagmur",
        Icerik::Toz { .. } => "toz",
        Icerik::Buhar { .. } => "buhar",
        Icerik::Kus { .. } => "kus",
        Icerik::Grup { .. } => "grup",
        Icerik::Efekt { .. } => "efekt",
        Icerik::Betik { .. } => "betik",
    }
}

/// Boşluklarla ayırır; tırnak içi bütündür, `\n` satır sonu olur.
pub(crate) fn parcala(satir: &str) -> Result<Vec<String>> {
    let mut v = Vec::new();
    let mut simdiki = String::new();
    let (mut tirnak, mut var) = (None::<char>, false);
    let mut it = satir.chars().peekable();
    while let Some(c) = it.next() {
        match tirnak {
            Some(t) if c == t => tirnak = None,
            _ if c == '\\' && it.peek() == Some(&'n') => {
                it.next();
                simdiki.push('\n');
                var = true;
            }
            Some(_) => simdiki.push(c),
            None if c == '"' || c == '\'' && (simdiki.is_empty() || simdiki.ends_with('=')) => {
                tirnak = Some(c);
                var = true;
            }
            None if c.is_whitespace() => {
                if var {
                    v.push(std::mem::take(&mut simdiki));
                    var = false;
                }
            }
            None => {
                simdiki.push(c);
                var = true;
            }
        }
    }
    if tirnak.is_some() {
        bail!("tırnak kapanmamış");
    }
    if var {
        v.push(simdiki);
    }
    Ok(v)
}

pub(crate) struct Secenekler {
    sirali: Vec<String>,
    adli: Vec<(String, String)>,
}

impl Secenekler {
    pub(crate) fn yeni(parcalar: &[String]) -> Secenekler {
        let mut s = Secenekler { sirali: vec![], adli: vec![] };
        for p in parcalar {
            match p.split_once('=') {
                Some((a, d)) if !a.is_empty() && a.chars().all(|c| c.is_alphanumeric() || c == '_') => s.adli.push((sade(a), d.to_string())),
                _ => s.sirali.push(p.clone()),
            }
        }
        s
    }

    pub(crate) fn al(&mut self, ad: &str) -> Option<String> {
        let i = self.adli.iter().position(|(a, _)| a == ad)?;
        Some(self.adli.remove(i).1)
    }

    pub(crate) fn sayi(&mut self, ad: &str) -> Result<Option<f64>> {
        self.al(ad).map(|v| v.trim_end_matches("sn").parse().with_context(|| format!("{ad}= sayı olmalı: {v}"))).transpose()
    }

    pub(crate) fn bayrak(&mut self, ad: &str) -> bool {
        let i = self.sirali.iter().position(|a| sade(a) == ad);
        i.map(|i| self.sirali.remove(i)).is_some()
    }

    /// Tanınmayan seçenek kalmasın: sessizce yutulursa yapay zekâ yaptığını sanır.
    pub(crate) fn bitti(&self) -> Result<()> {
        if let Some((a, _)) = self.adli.first() {
            bail!("bilinmeyen seçenek: {a}=");
        }
        if let Some(a) = self.sirali.first() {
            bail!("fazladan değer: {a}");
        }
        Ok(())
    }
}

/// Türkçe harfleri ve büyük harfi sadeleştirir ("Güç" = "guc").
pub(crate) fn sade(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'ç' | 'Ç' => 'c',
            'ğ' | 'Ğ' => 'g',
            'ı' | 'İ' => 'i',
            'ö' | 'Ö' => 'o',
            'ş' | 'Ş' => 's',
            'ü' | 'Ü' => 'u',
            ' ' => '_',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

pub fn calistir(p: &mut Proje, dis: &Dis, metin: &str) -> Result<Sonuc> {
    let mut q = p.clone();
    let mut s = Sonuc::default();
    for (no, satir) in metin.lines().enumerate() {
        let satir = satir.trim();
        if satir.is_empty() || satir.starts_with('#') {
            continue;
        }
        // `mac` satırının sonu JSON olabilir: sözcüklere ayrılmadan okunur.
        let sonuc = match satir.strip_prefix("mac ") {
            Some(kalan) => mac_komutu(&mut q, dis, kalan, &mut s),
            None => match satir.strip_prefix("veri ") {
                Some(kalan) => veri_komutu(&mut q, kalan, &mut s),
                None => parcala(satir).and_then(|v| uygula_satir(&mut q, dis, &v, &mut s)),
            },
        };
        sonuc
            .map_err(|e| anyhow!("{}. satır \"{satir}\": {e:#}. Hiçbir değişiklik kaydedilmedi.", no + 1))?;
        s.islem += 1;
    }
    if s.islem == 0 {
        bail!("komut yok");
    }
    q.sahneler.sort_by(|a, b| a.bas.total_cmp(&b.bas));
    *p = q;
    Ok(s)
}

/// `mac <sahne>/<kimlik> saha|kale|kafa <veri.json | {json}>`: maç sahnesi katmanı ekler ya da verisini değiştirir.
fn mac_komutu(p: &mut Proje, dis: &Dis, satir: &str, s: &mut Sonuc) -> Result<()> {
    let ayir = |m: &str| -> (String, String) {
        let m = m.trim();
        let i = m.find(char::is_whitespace).unwrap_or(m.len());
        (m[..i].to_string(), m[i..].trim().to_string())
    };
    let (hedef, kalan) = ayir(satir);
    let (tur, veri) = ayir(&kalan);
    let (sid, kid) = hedef.split_once('/').context("hedef <sahne>/<kimlik> olmalı")?;
    if !matches!(tur.as_str(), "saha" | "kale" | "kafa" | "serit") {
        bail!("tür saha, kale, kafa ya da serit olmalı");
    }
    let veri = veri.trim_matches('"');
    let metin = if veri.starts_with('{') {
        veri.to_string()
    } else {
        let y = std::path::Path::new(veri);
        let y = if y.is_absolute() { y.to_path_buf() } else { dis.dizin.join(y) };
        std::fs::read_to_string(&y).with_context(|| format!("veri dosyası okunamadı: {}", y.display()))?
    };
    let ayar: serde_json::Value = serde_json::from_str(metin.trim_start_matches('\u{feff}')).context("maç verisi geçerli JSON değil")?;
    let si = sahne_no(p, sid)?;
    let icerik = Icerik::Betik { ad: format!("mac_{tur}"), ayar };
    let katmanlar = &mut p.sahneler[si].katmanlar;
    match katmanlar.iter_mut().find(|k| k.id == kid) {
        Some(k) => k.icerik = icerik,
        // Skor şeridi her şeyin üstünde durur.
        None if tur == "serit" => {
            let mut k = bos_katman(kid, icerik);
            k.ekran = true;
            katmanlar.push(k);
        }
        None => {
            // Saha bütün ekranı kaplar: arka planın hemen üstüne, yazıların altına.
            let yer = katmanlar.iter().position(|k| k.id == "arka").map_or(0, |i| i + 1);
            katmanlar.insert(yer, bos_katman(kid, icerik));
        }
    }
    s.dokun(sid);
    Ok(())
}

/// `veri <sahne>/<kimlik> <yol> <değer|sil>`: maç katmanının verisinde tek alan. Değer satırın sonuna kadar JSON.
fn veri_komutu(p: &mut Proje, satir: &str, s: &mut Sonuc) -> Result<()> {
    let ayir = |m: &str| -> (String, String) {
        let m = m.trim();
        let i = m.find(char::is_whitespace).unwrap_or(m.len());
        (m[..i].to_string(), m[i..].trim().to_string())
    };
    let (hedef, kalan) = ayir(satir);
    let (yol, ham) = ayir(&kalan);
    let (sid, kid) = hedef.split_once('/').context("hedef <sahne>/<kimlik> olmalı")?;
    if ham.is_empty() {
        bail!("veri <sahne>/<kimlik> <yol> <değer|sil> biçiminde yaz");
    }
    let deger = match ham.as_str() {
        "sil" => None,
        h => Some(match serde_json::from_str(h) {
            Ok(v) => v,
            Err(e) if h.starts_with(['[', '{', '"']) => bail!("değer geçerli JSON değil: {e}"),
            Err(_) => serde_json::Value::String(h.to_string()),
        }),
    };
    let si = sahne_no(p, sid)?;
    let k = p.sahneler[si].katmanlar.iter_mut().find(|k| k.id == kid).with_context(|| format!("'{kid}' katmanı yok"))?;
    let Icerik::Betik { ayar, .. } = &mut k.icerik else {
        bail!("'{kid}' maç katmanı değil; {sid}/{kid} anahtar=değer ile değiştir");
    };
    if crate::ornek::veri_yaz(ayar, &yol, deger)? {
        s.notlar.push(format!("{sid}/{kid}: '{yol}' yeni alan olarak eklendi (adını MAC.md ile doğrula)."));
    }
    s.dokun(sid);
    Ok(())
}

/// `ornek "Proje adı" [sahne]`: eski videonun kısa dökümü.
fn ornek_komutu(dis: &Dis, v: &[String], s: &mut Sonuc) -> Result<()> {
    let ad = v.first().context("proje adı ver")?;
    let yol = (dis.proje_bul)(ad).with_context(|| format!("'{ad}' projesi bulunamadı"))?;
    s.notlar.push(crate::ornek::dok(&Proje::oku(&yol)?, v.get(1).map(String::as_str))?);
    s.okuma += 1;
    Ok(())
}

fn uygula_satir(p: &mut Proje, dis: &Dis, v: &[String], s: &mut Sonuc) -> Result<()> {
    let ilk = v[0].as_str();
    let kalan = &v[1..];
    match sade(ilk).as_str() {
        "sahne" => sahne_komutu(p, kalan, s),
        "zemin" => crate::koy::zemin(p, dis, kalan, s),
        "koy" => crate::koy::koy(p, dis, kalan, s),
        "agiz" => agiz_komutu(p, dis, kalan, s),
        "bagla" => bagla(p, kalan, s),
        "sil" => sil(p, kalan, s),
        "kopya" => kopya(p, kalan, s),
        "al" => al(p, dis, kalan, s),
        "ornek" => ornek_komutu(dis, kalan, s),
        "ses" => ses(p, dis, kalan),
        "altyazi" => altyazi(p, dis, kalan, s),
        "proje" => proje_ayari(p, kalan),
        t @ ("arka" | "resim" | "video" | "yazi" | "renk" | "sekil" | "efekt" | "yagmur" | "toz" | "dizi" | "yuruyen") => katman_komutu(p, dis, Some(t), kalan, s),
        _ if ilk.contains('/') => katman_komutu(p, dis, None, v, s),
        x => bail!("bilinmeyen komut: {x}"),
    }
}

pub(crate) fn sahne_no(p: &Proje, id: &str) -> Result<usize> {
    p.sahneler.iter().position(|s| s.id == id).ok_or_else(|| anyhow!("'{id}' sahnesi yok. Sahneler: {}", crate::komut::kimlikler(p.sahneler.iter().map(|s| s.id.clone()))))
}

fn son_an(p: &Proje) -> f64 {
    p.sahneler.iter().map(|s| s.bas + s.sure).fold(0.0, f64::max)
}

/// `sinir`den itibaren başlayan sahneleri ve ses kliplerini `fark` kadar kaydırır.
fn kaydir(p: &mut Proje, sinir: f64, fark: f64) {
    for s in &mut p.sahneler {
        if s.bas >= sinir - 1e-6 {
            s.bas += fark;
        }
    }
    for k in p.ses.iter_mut().flat_map(|i| i.klipler.iter_mut()) {
        if k.bas >= sinir - 1e-6 {
            k.bas += fark;
        }
    }
}

/// Yeni sahnenin yeri: `once`/`sonra` verilmişse araya (sonrakiler kayar), yoksa sona.
fn yer_ac(p: &mut Proje, o: &mut Secenekler, sure: f64) -> Result<f64> {
    let bas = if let Some(id) = o.al("once") {
        p.sahneler[sahne_no(p, &id)?].bas
    } else if let Some(id) = o.al("sonra") {
        let s = &p.sahneler[sahne_no(p, &id)?];
        s.bas + s.sure
    } else {
        return Ok(son_an(p));
    };
    kaydir(p, bas, sure);
    Ok(bas)
}

fn sahne_komutu(p: &mut Proje, v: &[String], s: &mut Sonuc) -> Result<()> {
    let id = v.first().context("sahne kimliği ver")?.clone();
    if id.contains('/') {
        bail!("sahne kimliğinde / olmaz");
    }
    let mut o = Secenekler::yeni(&v[1..]);
    let sure = match o.sirali.first() {
        Some(x) if x.trim_end_matches("sn").parse::<f64>().is_ok() => Some(o.sirali.remove(0).trim_end_matches("sn").parse::<f64>()?),
        _ => o.sayi("sure")?,
    };
    if sure.is_some_and(|x| x <= 0.0) {
        bail!("süre 0'dan büyük olmalı");
    }
    let i = match p.sahneler.iter().position(|x| x.id == id) {
        Some(i) => {
            if let Some(yeni) = sure {
                let (son, fark) = (p.sahneler[i].bas + p.sahneler[i].sure, yeni - p.sahneler[i].sure);
                p.sahneler[i].sure = yeni;
                if fark.abs() > 1e-9 {
                    kaydir(p, son, fark);
                    s.notlar.push(format!("{id}: süre {yeni:.1} sn oldu, sonrakiler {fark:+.1} sn kaydı."));
                }
            }
            i
        }
        None => {
            let sure = sure.unwrap_or(5.0);
            let bas = yer_ac(p, &mut o, sure)?;
            p.sahneler.push(Sahne { id: id.clone(), ad: id.clone(), bas, sure, gecis: 0.0, kayma: 0.0, kamera: None, parlaklik: Anim::Sabit(1.0), katmanlar: vec![] });
            p.sahneler.len() - 1
        }
    };
    let sc = &mut p.sahneler[i];
    if let Some(g) = o.sayi("gecis")? {
        sc.gecis = g.max(0.0);
    }
    if let Some(a) = o.al("ad") {
        sc.ad = a;
    }
    if let Some(k) = o.al("kamera") {
        if k == "yok" {
            sc.kamera = None;
        } else {
            let kamera = sc.kamera.get_or_insert_with(Default::default);
            kamera.davranislar.retain(|d| !matches!(d, Davranis::Hareket { .. }));
            let (ad, guc) = hareket_coz(&k)?;
            kamera.davranislar.push(Davranis::Hareket { ad, guc });
        }
    }
    o.bitti()?;
    s.dokun(&id);
    Ok(())
}

fn hareket_coz(v: &str) -> Result<(String, f64)> {
    let (ad, guc) = match v.split_once(':') {
        Some((a, g)) => (a, g.parse::<f64>().context("güç sayı olmalı")?),
        None => (v, 1.0),
    };
    let ad = sade(ad);
    const GECERLI: [&str; 10] = ["yaklas", "uzaklas", "sola", "saga", "yukari", "asagi", "nefes", "suzul", "salla", "titre"];
    if !GECERLI.contains(&ad.as_str()) {
        bail!("bilinmeyen hareket '{ad}'. Geçerli: {}", GECERLI.join(", "));
    }
    Ok((ad, guc))
}

/// `ad[@başlama][:süre]`
pub(crate) fn gecis_coz(v: &str, gecerli: &[&str]) -> Result<(String, f64, f64)> {
    let (bas, sure) = match v.split_once(':') {
        Some((a, s)) => (a, s.parse::<f64>().context("geçiş süresi sayı olmalı")?),
        None => (v, 0.0),
    };
    let (ad, t) = match bas.split_once('@') {
        Some((a, t)) => (a, t.parse::<f64>().context("@ sonrası saniye olmalı")?),
        None => (bas, 0.0),
    };
    let ad = sade(ad);
    if !gecerli.contains(&ad.as_str()) {
        bail!("bilinmeyen geçiş '{ad}'. Geçerli: {}", gecerli.join(", "));
    }
    Ok((ad, t, sure))
}

fn sil(p: &mut Proje, v: &[String], s: &mut Sonuc) -> Result<()> {
    let h = v.first().context("neyi sileceğimi yaz")?;
    if let Some(ses) = h.strip_prefix("ses:") {
        let (iz, no) = ses.split_once('/').map_or((ses, None), |(a, n)| (a, Some(n)));
        let i = p.ses.iter().position(|x| x.ad == iz).with_context(|| format!("'{iz}' ses izi yok"))?;
        match no {
            Some(n) => {
                let n: usize = n.parse().context("klip no sayı olmalı")?;
                if n >= p.ses[i].klipler.len() {
                    bail!("{n}. klip yok");
                }
                p.ses[i].klipler.remove(n);
            }
            None => {
                p.ses.remove(i);
            }
        }
        return Ok(());
    }
    match h.split_once('/') {
        Some((sc, k)) => {
            let i = sahne_no(p, sc)?;
            let l = &mut p.sahneler[i].katmanlar;
            let j = l.iter().position(|x| x.id == k).with_context(|| format!("'{k}' katmanı yok"))?;
            l.remove(j);
            s.dokun(sc);
        }
        None => {
            let i = sahne_no(p, h)?;
            let x = p.sahneler.remove(i);
            kaydir(p, x.bas + x.sure, -x.sure);
            s.notlar.push(format!("{h} silindi, sonrakiler {:.1} sn geri geldi.", x.sure));
        }
    }
    Ok(())
}

fn kopya(p: &mut Proje, v: &[String], s: &mut Sonuc) -> Result<()> {
    let (eski, yeni) = (v.first().context("sahne ver")?, v.get(1).context("yeni kimlik ver")?);
    let mut x = p.sahneler[sahne_no(p, eski)?].clone();
    if p.sahneler.iter().any(|y| &y.id == yeni) {
        bail!("'{yeni}' zaten var");
    }
    let mut o = Secenekler::yeni(&v[2..]);
    x.id = yeni.clone();
    x.ad = yeni.clone();
    x.bas = yer_ac(p, &mut o, x.sure)?;
    o.bitti()?;
    p.sahneler.push(x);
    s.dokun(yeni);
    Ok(())
}

/// Başka projeden sahne alır: dosyalar bu projeye kopyalanır.
fn al(p: &mut Proje, dis: &Dis, v: &[String], s: &mut Sonuc) -> Result<()> {
    let (ad, sc) = (v.first().context("proje adı ver")?, v.get(1).context("sahne ver")?);
    let yol = (dis.proje_bul)(ad).with_context(|| format!("'{ad}' projesi bulunamadı"))?;
    let kaynak = Proje::oku(&yol)?;
    let mut x = kaynak.sahneler[sahne_no(&kaynak, sc)?].clone();
    let kdizin = yol.parent().context("proje klasörü yok")?;
    let yeni = v.get(2).filter(|a| !a.contains('=')).cloned().unwrap_or_else(|| sc.clone());
    if p.sahneler.iter().any(|y| y.id == yeni) {
        bail!("'{yeni}' zaten var, başka kimlik ver");
    }
    x.id = yeni.clone();
    fn tasi(l: &mut [Katman], f: &mut dyn FnMut(&mut String) -> Result<()>) -> Result<()> {
        for k in l {
            match &mut k.icerik {
                Icerik::Resim { kaynak, .. } | Icerik::Video { kaynak, .. } | Icerik::Panorama { kaynak, .. } | Icerik::Su { kaynak, .. } | Icerik::Buhar { kaynak, .. } => f(kaynak)?,
                Icerik::IkiPoz { a, b } => {
                    f(a)?;
                    f(b)?;
                }
                Icerik::Dizi { kareler, .. } => {
                    for k in kareler {
                        f(k)?;
                    }
                }
                Icerik::Agiz { kapali, acik, .. } => {
                    f(kapali)?;
                    f(acik)?;
                }
                Icerik::Grup { katmanlar } => tasi(katmanlar, f)?,
                _ => {}
            }
        }
        Ok(())
    }
    let mut eksik = 0;
    tasi(&mut x.katmanlar, &mut |ad| {
        match kaynak.bul(kdizin, ad) {
            Some(f) => *ad = ice_al(p, dis.dizin, &f.to_string_lossy())?,
            None => eksik += 1,
        }
        Ok(())
    })?;
    x.bas = son_an(p);
    p.sahneler.push(x);
    if eksik > 0 {
        s.notlar.push(format!("{yeni}: {eksik} dosya kaynak projede bulunamadı."));
    }
    s.dokun(&yeni);
    Ok(())
}

/// Dışarıdaki dosyayı proje içine kopyalar ve projede geçecek adı döndürür.
pub(crate) fn ice_al(p: &mut Proje, dizin: &Path, kaynak: &str) -> Result<String> {
    let yol = Path::new(kaynak);
    if !yol.is_absolute() {
        p.bul(dizin, kaynak).with_context(|| format!("dosya yok: {kaynak}"))?;
        return Ok(kaynak.replace('\\', "/"));
    }
    let bilgi = std::fs::metadata(yol).with_context(|| format!("dosya yok: {kaynak}"))?;
    // Büyük videolar kopyalanmaz.
    if yol.starts_with(dizin) || bilgi.len() > 200 << 20 {
        return Ok(kaynak.replace('\\', "/"));
    }
    // Ortak depo: aynı içerik tek kez durur, saydam klipler küçük WebM olur (depo.rs).
    let (ad, _) = crate::depo::depoya_al(dizin, yol)?;
    crate::depo::depoyu_bagla(p);
    Ok(ad)
}

/// Kelime zamanlarından karaoke altyazı: satır satır, söylenen kelime vurgulu. Her sahneye `as_…` katmanları;
/// yeniden çalıştırınca eskileri silinir, en üste yazılır.
fn altyazi(p: &mut Proje, dis: &Dis, v: &[String], s: &mut Sonuc) -> Result<()> {
    let dosya = v.first().context("kelime zamanları dosyası (json) ver")?;
    let mut o = Secenekler::yeni(&v[1..]);
    let (gw, gh) = (p.genislik as f32, p.yukseklik as f32);
    let birim = gw.min(gh) / 1080.0;
    let kaydir = o.sayi("bas")?.unwrap_or(0.0);
    let boyut = o.sayi("boyut")?.map_or(64.0 * birim, |x| x as f32);
    let y = o.sayi("y")?.unwrap_or(f64::from(gh) * 0.792);
    let renk = o.al("renk").unwrap_or_else(|| "#f4e9d8".into());
    let ek = YaziEk {
        cizgi: o.al("cizgi").unwrap_or_else(|| "#1b2238".into()),
        kalinlik: o.sayi("kalinlik")?.map_or(7.0 * birim, |x| x as f32),
        dusus: o.sayi("dusus")?.map_or(9.0 * birim, |x| x as f32),
        vurgu: o.al("vurgu").unwrap_or_else(|| "#f2b632".into()),
    };
    let font = match o.al("font") {
        Some(f) if f.to_lowercase().ends_with(".ttf") || f.to_lowercase().ends_with(".otf") => ice_al(p, dis.dizin, &f)?,
        Some(f) => f,
        None => "kalin".into(),
    };
    let sinir = o.sayi("harf")?.unwrap_or(26.0) as usize;
    o.bitti()?;

    let yol = if Path::new(dosya).is_absolute() { PathBuf::from(dosya) } else { dis.dizin.join(dosya) };
    let veri: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&yol).with_context(|| format!("dosya yok: {dosya}"))?)?;
    let liste = veri.get("kelimeler").unwrap_or(&veri).as_array().context("'kelimeler' listesi yok")?;
    let mut satirlar: Vec<Vec<(String, f64)>> = vec![vec![]];
    for k in liste {
        let w = k["w"].as_str().context("kelimede 'w' yok")?.trim();
        if !w.is_empty() {
            satirlar.last_mut().expect("en az bir satır").push((w.to_string(), k["bas"].as_f64().context("kelimede 'bas' yok")?));
        }
        if k["satir_sonu"].as_bool().unwrap_or(false) {
            satirlar.push(vec![]);
        }
    }
    satirlar.retain(|x| !x.is_empty());

    for sc in &mut p.sahneler {
        sc.katmanlar.retain(|k| !k.id.starts_with("as_"));
    }
    let uzunluk = |l: &[(String, f64)]| l.iter().map(|(w, _)| w.chars().count() + 1).sum::<usize>();
    for (li, satir) in satirlar.iter().enumerate() {
        let n = satir.len();
        let bas = satir[0].1 - 0.12;
        let son = satirlar.get(li + 1).map_or(f64::MAX, |x| x[0].1 - 0.12).min(satir[n - 1].1 + 1.6);
        // Uzun satır ikiye bölünür; virgülden bölmek yeğlenir.
        let toplam = uzunluk(satir);
        let mut kes = n;
        if toplam > sinir {
            let mut en_iyi = f64::MAX;
            let mut say = 0usize;
            for (j, (w, _)) in satir.iter().enumerate().take(n - 1) {
                say += w.chars().count() + 1;
                let fark = (say as f64 - toplam as f64 / 2.0).abs() - if w.ends_with(',') { 8.0 } else { 0.0 };
                if fark < en_iyi {
                    en_iyi = fark;
                    kes = j + 1;
                }
            }
        }
        let uzun = uzunluk(&satir[..kes]).max(uzunluk(&satir[kes..])).max(1);
        let px = boyut.min(900.0 * birim / (uzun as f32 * 0.56));
        // Durumlar: ilk kelimeden önce vurgusuz, sonra her kelime kendi süresince.
        let mut durumlar: Vec<(f64, f64, Option<usize>)> = vec![(bas, satir[0].1, None)];
        for j in 0..n {
            durumlar.push((satir[j].1.max(bas), if j + 1 < n { satir[j + 1].1 } else { son }, Some(j)));
        }
        for (a, b, aktif) in durumlar {
            if b - a < 0.02 {
                continue;
            }
            let yaz = |bas: usize, son: usize| (bas..son).map(|j| if Some(j) == aktif { format!("*{}*", satir[j].0) } else { satir[j].0.clone() }).collect::<Vec<_>>().join(" ");
            let metin = if kes < n { format!("{}\n{}", yaz(0, kes), yaz(kes, n)) } else { yaz(0, n) };
            for sc in &mut p.sahneler {
                let (x0, x1) = (a + kaydir - sc.bas, b + kaydir - sc.bas);
                if x1 <= 0.001 || x0 >= sc.sure - 0.001 {
                    continue;
                }
                let anahtar = |t: f64, d: f64| Anahtar { t: t + sc.kayma, d, e: Yumusatma::Basamak };
                let mut op = if x0 > 0.001 { vec![anahtar(0.0, 0.0), anahtar(x0, 1.0)] } else { vec![anahtar(0.0, 1.0)] };
                if x1 < sc.sure - 0.001 {
                    op.push(anahtar(x1, 0.0));
                }
                let mut k = bos_katman(
                    &format!("as_{li}_{}", aktif.map_or_else(|| "b".to_string(), |j| j.to_string())),
                    Icerik::Yazi { metin: metin.clone(), font: font.clone(), boyut: px, renk: renk.clone(), hiza: Hiza::Orta, golge: false, ek: Some(Box::new(ek.clone())) },
                );
                k.ekran = true;
                k.x = Anim::Sabit(f64::from(gw) / 2.0);
                k.y = Anim::Sabit(y);
                k.opaklik = Anim::Anahtarlar(op);
                sc.katmanlar.push(k);
                s.dokun(&sc.id.clone());
            }
        }
    }
    Ok(())
}

/// `bagla <sahne>/<id> <sahne>/<hedef> [dx=] [dy=]`: katmanın konumu hedefi izler (elde tutulan nesne).
/// `bagla <sahne>/<id> yok` bağı kaldırır. Hedef aynı sahnede olmalı.
fn bagla(p: &mut Proje, v: &[String], s: &mut Sonuc) -> Result<()> {
    let (sid, kid) = v.first().and_then(|h| h.split_once('/')).filter(|(_, b)| !b.is_empty()).context("katman <sahne>/<kimlik> olmalı")?;
    let hedef = v.get(1).context("hedef ver: <sahne>/<hedef> ya da yok")?;
    let si = sahne_no(p, sid)?;
    let mut o = Secenekler::yeni(v.get(2..).unwrap_or(&[]));
    let (dx, dy) = (o.sayi("dx")?.unwrap_or(0.0), o.sayi("dy")?.unwrap_or(0.0));
    o.bitti()?;
    let l = &mut p.sahneler[si].katmanlar;
    let i = l.iter().position(|k| k.id == kid).with_context(|| format!("'{kid}' katmanı yok"))?;
    if hedef == "yok" {
        l[i].bagli = None;
    } else {
        let (hs, hk) = hedef.split_once('/').context("hedef <sahne>/<kimlik> olmalı")?;
        if hs != sid {
            bail!("hedef aynı sahnede olmalı ('{sid}')");
        }
        if hk == kid {
            bail!("katman kendine bağlanamaz");
        }
        if !l.iter().any(|k| k.id == hk) {
            bail!("'{hk}' katmanı yok");
        }
        l[i].bagli = Some(Bagli { hedef: hk.into(), dx, dy });
    }
    s.dokun(sid);
    Ok(())
}

/// `agiz <sahne>/<id> <kapali> <acik> <kelimeler.json> [fps=12] [bas=sn]`: kelime zamanlarından konuşan ağız.
/// Zamanlar sahnenin kendi saatidir (0 = sahne başı); `bas=` hepsini o kadar kaydırır. Bitişi olmayan kelime
/// bir sonraki kelimenin başına kadar (0.08 sn boşlukla) sürer; son kelime 0.35 sn.
fn agiz_komutu(p: &mut Proje, dis: &Dis, v: &[String], s: &mut Sonuc) -> Result<()> {
    let (sid, kid) = v.first().and_then(|h| h.split_once('/')).filter(|(_, b)| !b.is_empty()).context("hedef <sahne>/<kimlik> olmalı")?;
    let (kapali, acik, dosya) = (v.get(1).context("kapalı ağız çizimi ver")?, v.get(2).context("açık ağız çizimi ver")?, v.get(3).context("kelimeler.json ver")?);
    let mut o = Secenekler::yeni(&v[4..]);
    let fps = o.sayi("fps")?.unwrap_or(12.0).clamp(1.0, 60.0) as f32;
    let kaydir = o.sayi("bas")?.unwrap_or(0.0);
    o.bitti()?;
    let si = sahne_no(p, sid)?;
    let kapali_ad = ice_al(p, dis.dizin, kapali)?;
    let acik_ad = ice_al(p, dis.dizin, acik)?;

    let yol = if Path::new(dosya).is_absolute() { PathBuf::from(dosya) } else { dis.dizin.join(dosya) };
    let veri: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&yol).with_context(|| format!("dosya yok: {dosya}"))?)?;
    let liste = veri.get("kelimeler").unwrap_or(&veri).as_array().context("'kelimeler' listesi yok")?;
    let mut kelimeler: Vec<(f64, Option<f64>)> = Vec::new();
    for k in liste {
        if k["w"].as_str().is_some_and(|w| w.trim().is_empty()) {
            continue;
        }
        kelimeler.push((k["bas"].as_f64().context("kelimede 'bas' yok")?, k["bitis"].as_f64()));
    }
    let mut zamanlar: Vec<[f64; 2]> = Vec::with_capacity(kelimeler.len());
    for (i, &(bas, bitis)) in kelimeler.iter().enumerate() {
        let sonraki = kelimeler.get(i + 1).map(|x| x.0);
        let bit = bitis.unwrap_or_else(|| sonraki.map_or(bas + 0.35, |n| (n - 0.08).max(bas + 0.1)));
        if bit > bas {
            zamanlar.push([bas + kaydir, bit + kaydir]);
        }
    }

    let (gw, gh) = (p.genislik as f32, p.yukseklik as f32);
    let dosya_yolu = p.bul(dis.dizin, &kapali_ad).context("ağız çizimi bulunamadı")?;
    let dogal = image::image_dimensions(&dosya_yolu).map(|(a, b)| (a as f32, b as f32)).unwrap_or((gw, gh));
    let (w, h) = boyutla(dogal, None, None, gw, gh, false);
    let icerik = Icerik::Agiz { kapali: kapali_ad, acik: acik_ad, zamanlar, fps, w, h };
    let katmanlar = &mut p.sahneler[si].katmanlar;
    match katmanlar.iter_mut().find(|k| k.id == kid) {
        Some(k) => k.icerik = icerik,
        None => {
            // Kare dizisi gibi: sahne ortasına, dönme merkezi kendi ortası.
            let mut k = bos_katman(kid, icerik);
            k.x = Anim::Sabit(f64::from((gw - w) / 2.0));
            k.y = Anim::Sabit(f64::from((gh - h) / 2.0));
            k.merkez = [w / 2.0, h / 2.0];
            katmanlar.push(k);
        }
    }
    s.dokun(sid);
    Ok(())
}

fn ses(p: &mut Proje, dis: &Dis, v: &[String]) -> Result<()> {
    let iz = v.first().context("ses izinin adını ver")?.clone();
    let hedef = v.get(1).context("dosya ya da klip no ver")?.clone();
    let mut o = Secenekler::yeni(&v[2..]);
    let i = match p.ses.iter().position(|x| x.ad == iz) {
        Some(i) => i,
        None => {
            p.ses.push(SesIzi { ad: iz.clone(), seviye: 1.0, sessiz: false, klipler: vec![] });
            p.ses.len() - 1
        }
    };
    let bas = match o.al("bas") {
        None => None,
        Some(v) => Some(match v.parse::<f64>() {
            Ok(x) => x,
            Err(_) => {
                let (sc, ek) = v.split_once('+').map_or((v.as_str(), 0.0), |(a, e)| (a, e.parse().unwrap_or(0.0)));
                p.sahneler[sahne_no(p, sc)?].bas + ek
            }
        }),
    };
    let dongu = o.bayrak("dongu");
    let (sure, ofset) = (o.sayi("sure")?, o.sayi("ofset")?);
    let (seviye, giris, cikis) = (o.sayi("seviye")?, o.sayi("giris")?, o.sayi("cikis")?);
    let klip: &mut SesKlip = match hedef.parse::<usize>() {
        Ok(n) => p.ses[i].klipler.get_mut(n).with_context(|| format!("{n}. klip yok"))?,
        Err(_) => {
            let kaynak = ice_al(p, dis.dizin, &hedef)?;
            let b = bas.unwrap_or(0.0);
            let uzunluk = match sure {
                Some(x) => x,
                None if dongu => (son_an(p) - b).max(1.0),
                None => {
                    let f = p.bul(dis.dizin, &kaynak).context("ses dosyası bulunamadı")?;
                    raven_ses::sure(&f).context("ses süresi okunamadı, sure= ver")? - ofset.unwrap_or(0.0)
                }
            };
            p.ses[i].klipler.push(SesKlip { kaynak, bas: b, sure: uzunluk, ofset: 0.0, seviye: 1.0, giris: 0.0, cikis: 0.0, dongu });
            let n = p.ses[i].klipler.len() - 1;
            &mut p.ses[i].klipler[n]
        }
    };
    if let Some(x) = bas {
        klip.bas = x;
    }
    if let Some(x) = sure {
        klip.sure = x;
    }
    if let Some(x) = ofset {
        klip.ofset = x;
    }
    if let Some(x) = seviye {
        klip.seviye = x as f32;
    }
    if let Some(x) = giris {
        klip.giris = x as f32;
    }
    if let Some(x) = cikis {
        klip.cikis = x as f32;
    }
    if dongu {
        klip.dongu = true;
    }
    o.bitti()
}

fn proje_ayari(p: &mut Proje, v: &[String]) -> Result<()> {
    let mut o = Secenekler::yeni(v);
    if let Some(a) = o.al("ad") {
        p.ad = a;
    }
    if let Some(a) = o.al("arka") {
        p.arka = a;
    }
    if let Some(a) = o.sayi("fps")? {
        p.fps = a.clamp(1.0, 120.0);
    }
    o.bitti()
}

/// "120", "50%" ya da anahtar kare listesi "0:100,2:300".
fn deger_coz(v: &str, tam: f64, kayma: f64, cevir: &dyn Fn(f64) -> f64) -> Result<Anim> {
    let tek = |x: &str| -> Result<f64> {
        Ok(match x.strip_suffix('%') {
            Some(y) => y.parse::<f64>().with_context(|| format!("sayı olmalı: {x}"))? / 100.0 * tam,
            None => x.parse::<f64>().with_context(|| format!("sayı olmalı: {x}"))?,
        })
    };
    if !v.contains(':') {
        return Ok(Anim::Sabit(cevir(tek(v)?)));
    }
    let mut k = Vec::new();
    for parca in v.split(',') {
        let (t, d) = parca.split_once(':').context("anahtar kare saniye:değer olmalı")?;
        k.push(Anahtar { t: t.parse::<f64>().context("saniye sayı olmalı")? + kayma, d: cevir(tek(d)?), e: Yumusatma::Yumusak });
    }
    k.sort_by(|a, b| a.t.total_cmp(&b.t));
    Ok(Anim::Anahtarlar(k))
}

/// Metni genişliğe göre satırlara böler (harf başına yaklaşık 0.55 × boyut). Elle konan satır sonu korunur.
fn sar(metin: &str, boyut: f32, en: f32) -> String {
    let sinir = ((en / (boyut * 0.55)) as usize).max(6);
    metin
        .split('\n')
        .map(|satir| {
            let mut cikti = String::new();
            let mut uzun = 0;
            for kelime in satir.split_whitespace() {
                let n = kelime.chars().count();
                if uzun > 0 && uzun + 1 + n > sinir {
                    cikti.push('\n');
                    uzun = 0;
                } else if uzun > 0 {
                    cikti.push(' ');
                    uzun += 1;
                }
                cikti.push_str(kelime);
                uzun += n;
            }
            cikti
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Katmanın kutusu (genişlik, yükseklik) ve x,y'nin kutu ortasına göre farkı.
fn olculer(k: &Icerik, gw: f32, gh: f32) -> (f32, f32, f32, f32) {
    match k {
        Icerik::Resim { w, h, .. } | Icerik::Video { w, h, .. } | Icerik::Duz { w, h, .. } | Icerik::Efekt { w, h, .. } | Icerik::Dizi { w, h, .. } | Icerik::Agiz { w, h, .. } => {
            let (w, h) = (if *w > 0.0 { *w } else { gw }, if *h > 0.0 { *h } else { gh });
            (w, h, -w / 2.0, -h / 2.0)
        }
        Icerik::Yazi { metin, boyut, hiza, .. } => {
            let satir = metin.split('\n').count() as f32;
            let en = metin.split('\n').map(|s| s.chars().count()).max().unwrap_or(0) as f32 * boyut * 0.55;
            let yuk = satir * boyut * 1.2;
            let dx = match hiza {
                Hiza::Sol => -en / 2.0,
                Hiza::Orta => 0.0,
                Hiza::Sag => en / 2.0,
            };
            // Yazının resmi çevresinde boyutun 0.35'i kadar pay var, üst satır y'den başlar.
            (en, yuk, dx, -yuk / 2.0)
        }
        // Şekil ve parçacıklar kendi koordinatlarında: x,y kaydırmadır.
        _ => (gw, gh, -gw / 2.0, -gh / 2.0),
    }
}

pub(crate) fn bos_katman(id: &str, icerik: Icerik) -> Katman {
    Katman {
        id: id.into(),
        ad: id.into(),
        gorunur: true,
        kilitli: false,
        x: Anim::Sabit(0.0),
        y: Anim::Sabit(0.0),
        olcek_x: Anim::Sabit(1.0),
        olcek_y: Anim::Sabit(1.0),
        donme: Anim::Sabit(0.0),
        merkez: [0.0, 0.0],
        opaklik: Anim::Sabit(1.0),
        karisim: Karisim::Normal,
        maske: None,
        ekran: false,
        davranislar: vec![],
        bagli: None,
        koy: None,
        icerik,
    }
}

/// Çizim dosyasını bulur: uzantı verilmişse olduğu gibi, verilmemişse png sonra webp denenir.
pub(crate) fn cizim_bul(p: &Proje, dis: &Dis, ad: &str) -> Option<PathBuf> {
    let var = |a: &str| p.bul(dis.dizin, a);
    let l = ad.to_lowercase();
    if [".png", ".webp", ".jpg", ".jpeg"].iter().any(|u| l.ends_with(u)) {
        return var(ad);
    }
    ["png", "webp"].iter().find_map(|u| var(&format!("{ad}.{u}")))
}

/// Kare dizisi listesi. `yuruyen`: `<kim>_kosA, C, B, D` (4 pozlu yürüyüş döngüsü). Değilse virgüllü liste ya da
/// `<önek>_1, _2, ...` numaralı dosyalar. Dosyalar proje deposuna alınır.
fn dizi_kareleri(p: &mut Proje, dis: &Dis, spec: &str, yuruyen: bool) -> Result<Vec<String>> {
    let mut bulunan: Vec<PathBuf> = vec![];
    if yuruyen {
        for harf in ["A", "C", "B", "D"] {
            let f = cizim_bul(p, dis, &format!("{spec}_kos{harf}")).or_else(|| cizim_bul(p, dis, &format!("{spec}{harf}"))).with_context(|| format!("koşu pozu yok: {spec}_kos{harf}"))?;
            bulunan.push(f);
        }
    } else if spec.contains(',') {
        for a in spec.split(',').map(str::trim).filter(|a| !a.is_empty()) {
            bulunan.push(cizim_bul(p, dis, a).with_context(|| format!("kare yok: {a}"))?);
        }
    } else {
        // Numaralı dizi: önek_1 ya da önek1 (ilk bulunan desen sürdürülür).
        for desen in [|o: &str, n: usize| format!("{o}_{n}"), |o: &str, n: usize| format!("{o}{n}")] {
            bulunan.clear();
            for n in 1..=400 {
                match cizim_bul(p, dis, &desen(spec, n)) {
                    Some(f) => bulunan.push(f),
                    None => break,
                }
            }
            if !bulunan.is_empty() {
                break;
            }
        }
        if bulunan.is_empty() {
            let tek = cizim_bul(p, dis, spec).with_context(|| format!("kare dizisi bulunamadı: {spec} (önek_1, önek_2 ... ya da a.png,b.png)"))?;
            bulunan.push(tek);
        }
    }
    bulunan.iter().map(|f| ice_al(p, dis.dizin, &f.to_string_lossy())).collect()
}

/// Resmi/videoyu istenen boya getirir. `kapla`: ekranı tamamen örtsün.
fn boyutla(dogal: (f32, f32), en: Option<f32>, boy: Option<f32>, gw: f32, gh: f32, kapla: bool) -> (f32, f32) {
    let (dw, dh) = (dogal.0.max(1.0), dogal.1.max(1.0));
    match (en, boy) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w * dh / dw),
        (None, Some(h)) => (h * dw / dh, h),
        (None, None) => {
            let k = if kapla { (gw / dw).max(gh / dh) } else { (gw * 0.9 / dw).min(gh * 0.8 / dh).min(1.0) };
            (dw * k, dh * k)
        }
    }
}

fn katman_komutu(p: &mut Proje, dis: &Dis, komut: Option<&str>, v: &[String], s: &mut Sonuc) -> Result<()> {
    let hedef = v.first().context("sahne/kimlik ver")?;
    let (sid, kid) = match (komut, hedef.split_once('/')) {
        (Some("arka"), None) => (hedef.as_str(), "arka"),
        (_, Some((a, b))) if !b.is_empty() => (a, b),
        _ => bail!("hedef <sahne>/<kimlik> olmalı"),
    };
    let si = sahne_no(p, sid)?;
    let (gw, gh) = (p.genislik as f32, p.yukseklik as f32);
    let dikey = gh > gw;
    let birim = gw.min(gh) / 1080.0;
    let mut o = Secenekler::yeni(&v[1..]);
    let mevcut = p.sahneler[si].katmanlar.iter().position(|k| k.id == kid);
    let uzunluk = |o: &mut Secenekler, ad: &str, tam: f32| -> Result<Option<f32>> {
        o.al(ad)
            .map(|v| match v.strip_suffix('%') {
                Some(y) => Ok(y.parse::<f32>()? / 100.0 * tam),
                None => v.parse::<f32>().with_context(|| format!("{ad}= sayı ya da yüzde olmalı")),
            })
            .transpose()
    };
    let (en, boy) = (uzunluk(&mut o, "en", gw)?, uzunluk(&mut o, "boy", gh)?);

    // Yeni katman: içerik ve varsayılan yer.
    let mut yeni_mi = mevcut.is_none();
    let mut varsayilan_yer = (gw / 2.0, gh / 2.0);
    let stil = o.al("stil").map(|x| sade(&x));
    let kaynak = if o.sirali.first().is_some_and(|a| !matches!(sade(a).as_str(), "gizle" | "goster" | "dongu")) { Some(o.sirali.remove(0)) } else { None };
    let mut k = match mevcut {
        Some(i) => p.sahneler[si].katmanlar[i].clone(),
        None => {
            let komut = komut.with_context(|| format!("'{kid}' katmanı yok. Eklemek için komutla yaz (resim, yazi, ...). Katmanlar: {}", crate::komut::kimlikler(p.sahneler[si].katmanlar.iter().map(|k| k.id.clone()))))?;
            let mut k = match komut {
                "yazi" => bos_katman(kid, Icerik::Yazi { metin: String::new(), font: "kalin".into(), boyut: 72.0 * birim, renk: "#ffffff".into(), hiza: Hiza::Orta, golge: true, ek: None }),
                "yagmur" => bos_katman(kid, Icerik::Yagmur { guc: 0.6 }),
                "toz" => bos_katman(kid, Icerik::Toz { x: 0.0, y: 0.0, w: gw, h: gh }),
                "sekil" => bos_katman(kid, Icerik::Sekil { yol: String::new(), dolgu: String::new(), cizgi: "#ffffff".into(), kalinlik: 6.0 * birim, kirp: Anim::Sabit(1.0), kesik: None }),
                "efekt" => {
                    let ad = kaynak.as_deref().context("efekt adı ver: parilti, renk, dalga, ates, huzme ya da efekt/<ad>.wgsl")?;
                    let deger = EFEKTLER.iter().find(|e| e.0 == ad).map(|e| e.2.iter().map(|a| a.1).collect()).unwrap_or_default();
                    let (w, h) = if ad == "ates" { (600.0 * birim, 500.0 * birim) } else { (0.0, 0.0) };
                    if ad == "ates" {
                        varsayilan_yer = (gw / 2.0, gh - h / 2.0);
                    }
                    bos_katman(kid, Icerik::Efekt { ad: ad.into(), deger, resim: String::new(), w, h })
                }
                "renk" => bos_katman(kid, Icerik::Duz { renk: "#101020".into(), w: 0.0, h: 0.0 }),
                "arka" if kaynak.as_deref().is_some_and(|a| a.starts_with('#')) => bos_katman(kid, Icerik::Duz { renk: String::new(), w: 0.0, h: 0.0 }),
                "video" => bos_katman(kid, Icerik::Video { kaynak: String::new(), ofset: 0.0, w: 0.0, h: 0.0 }),
                "dizi" | "yuruyen" => bos_katman(kid, Icerik::Dizi { kareler: vec![], fps: 8.0, kip: "dongu".into(), w: 0.0, h: 0.0 }),
                _ => bos_katman(kid, Icerik::Resim { kaynak: String::new(), w: 0.0, h: 0.0 }),
            };
            // Yazı ve efektler kamera hareketinden etkilenmez.
            k.ekran = matches!(komut, "yazi" | "efekt");
            k
        }
    };
    // Komut türü değiştiyse (ör. arka: renk yerine resim) içerik yenilenir.
    if komut == Some("arka")
        && let Some(a) = &kaynak
    {
        let renk = a.starts_with('#');
        if renk != matches!(k.icerik, Icerik::Duz { .. }) {
            k.icerik = if renk { Icerik::Duz { renk: String::new(), w: 0.0, h: 0.0 } } else { Icerik::Resim { kaynak: String::new(), w: 0.0, h: 0.0 } };
            yeni_mi = true;
        }
    }
    let eski_olcu = olculer(&k.icerik, gw, gh);

    // İçerik.
    let metin_secenek = o.al("metin");
    let boyut_secenek = o.sayi("boyut")?;
    let renk_secenek = o.al("renk");
    match &mut k.icerik {
        Icerik::Yazi { metin, boyut, renk, hiza, font, golge, ek } => {
            let (cizgi, kalinlik, dusus, vurgu) = (o.al("cizgi"), o.sayi("kalinlik")?, o.sayi("dusus")?, o.al("vurgu"));
            if cizgi.is_some() || kalinlik.is_some() || dusus.is_some() || vurgu.is_some() {
                let e = ek.get_or_insert_with(Default::default);
                if let Some(c) = cizgi {
                    e.cizgi = if c == "yok" { String::new() } else { c };
                }
                if let Some(a) = kalinlik {
                    e.kalinlik = a as f32;
                } else if e.kalinlik == 0.0 && !e.cizgi.is_empty() {
                    e.kalinlik = 7.0 * birim;
                }
                if let Some(a) = dusus {
                    e.dusus = a as f32;
                }
                if let Some(v) = vurgu {
                    e.vurgu = v;
                }
            }
            let yazilan = kaynak.clone().or(metin_secenek);
            if let Some(st) = &stil {
                let (b, r, y, gir) = match st.as_str() {
                    "baslik" => (96.0, "#ffffff", if dikey { 0.22 } else { 0.44 }, "yuksel"),
                    "alt" => (58.0, "#ffffff", if dikey { 0.72 } else { 0.85 }, "belir"),
                    "vurgu" => (132.0, "#ffd23f", 0.5, "patla"),
                    "not" => (38.0, "#d8d8e8", if dikey { 0.78 } else { 0.92 }, "belir"),
                    x => bail!("bilinmeyen stil '{x}' (baslik, alt, vurgu, not)"),
                };
                *boyut = b * birim;
                *renk = r.into();
                *font = if st == "not" { String::new() } else { "kalin".into() };
                *golge = true;
                varsayilan_yer = (gw / 2.0, gh * y);
                if yeni_mi {
                    k.davranislar.push(Davranis::Gir { ad: gir.into(), t: 0.0, sure: 0.0 });
                }
            }
            if let Some(b) = boyut_secenek {
                *boyut = b as f32;
            }
            if let Some(r) = renk_secenek {
                *renk = r;
            }
            if let Some(h) = o.al("hiza") {
                *hiza = match sade(&h).as_str() {
                    "sol" => Hiza::Sol,
                    "sag" => Hiza::Sag,
                    _ => Hiza::Orta,
                };
            }
            if let Some(f) = o.al("font") {
                // Dosya verilirse proje içine kopyalanır.
                *font = if f.to_lowercase().ends_with(".ttf") || f.to_lowercase().ends_with(".otf") { ice_al(p, dis.dizin, &f)? } else { f };
            }
            if let Some(g) = o.al("golge") {
                *golge = g != "yok";
            }
            let genislik = uzunluk(&mut o, "sar", gw)?.unwrap_or(gw * 0.86);
            if let Some(m) = yazilan {
                *metin = sar(&m, *boyut, genislik);
            } else if boyut_secenek.is_some() || stil.is_some() {
                *metin = sar(&metin.replace('\n', " "), *boyut, genislik);
            }
            if metin.is_empty() {
                bail!("yazı metni ver");
            }
        }
        Icerik::Resim { kaynak: eski, w, h } | Icerik::Video { kaynak: eski, w, h, .. } => {
            if let Some(a) = &kaynak {
                *eski = ice_al(p, dis.dizin, a)?;
            }
            if eski.is_empty() {
                bail!("dosya ver");
            }
            if kaynak.is_some() || en.is_some() || boy.is_some() {
                let dosya = p.bul(dis.dizin, eski).context("dosya bulunamadı")?;
                let dogal = image::image_dimensions(&dosya).ok().or_else(|| video_boyutu(&dosya)).map(|(a, b)| (a as f32, b as f32));
                let dogal = dogal.unwrap_or((if *w > 0.0 { *w } else { gw }, if *h > 0.0 { *h } else { gh }));
                (*w, *h) = boyutla(dogal, en, boy, gw, gh, kid == "arka" || komut == Some("video"));
            }
            if let Some(a) = o.sayi("ofset")?
                && let Icerik::Video { ofset, .. } = &mut k.icerik
            {
                *ofset = a;
            }
        }
        Icerik::Dizi { kareler, fps, kip, w, h } => {
            if let Some(a) = &kaynak {
                *kareler = dizi_kareleri(p, dis, a, komut == Some("yuruyen"))?;
            }
            if kareler.is_empty() {
                bail!("kare dizisi ver: dizi <sahne>/<id> <önek> (önek_1, önek_2 ...) ya da a.png,b.png; yürüyen için: yuruyen <sahne>/<id> <kim> (kim_kosA, C, B, D)");
            }
            if let Some(a) = o.sayi("fps")? {
                *fps = a as f32;
            }
            if let Some(a) = o.al("kip") {
                *kip = sade(&a);
            }
            if kaynak.is_some() || en.is_some() || boy.is_some() {
                let dosya = p.bul(dis.dizin, &kareler[0]).context("ilk kare bulunamadı")?;
                let dogal = image::image_dimensions(&dosya).ok().map(|(a, b)| (a as f32, b as f32)).unwrap_or((gw, gh));
                (*w, *h) = boyutla(dogal, en, boy, gw, gh, false);
            }
        }
        Icerik::Duz { renk, w, h } => {
            if let Some(r) = kaynak.clone().or(renk_secenek) {
                *renk = r;
            }
            *w = en.unwrap_or(*w);
            *h = boy.unwrap_or(*h);
        }
        Icerik::Efekt { ad, deger, resim, w, h } => {
            if let Some(a) = &kaynak {
                if a != ad {
                    *deger = EFEKTLER.iter().find(|e| e.0 == a).map(|e| e.2.iter().map(|x| x.1).collect()).unwrap_or_default();
                }
                *ad = a.clone();
            }
            *w = en.unwrap_or(*w);
            *h = boy.unwrap_or(*h);
            if let Some(a) = o.al("resim") {
                *resim = ice_al(p, dis.dizin, &a)?;
            }
            match EFEKTLER.iter().find(|e| e.0 == ad.as_str()) {
                Some((_, _, ayarlar)) => {
                    deger.resize(ayarlar.len(), 0.0);
                    for (i, (etiket, ..)) in ayarlar.iter().enumerate() {
                        if let Some(x) = o.sayi(&sade(etiket))? {
                            deger[i] = x as f32;
                        }
                    }
                }
                None => {
                    for i in 0..6 {
                        if let Some(x) = o.sayi(&format!("d{i}"))? {
                            deger.resize(6, 0.0);
                            deger[i] = x as f32;
                        }
                    }
                }
            }
        }
        Icerik::Sekil { yol, dolgu, cizgi, kalinlik, kirp, .. } => {
            if let Some(a) = &kaynak {
                *yol = a.clone();
            }
            if let Some(a) = o.al("dolgu") {
                *dolgu = a;
            }
            if let Some(a) = o.al("cizgi") {
                *cizgi = a;
            }
            if let Some(a) = o.sayi("kalinlik")? {
                *kalinlik = a as f32;
            }
            if let Some(a) = o.al("ciz") {
                *kirp = deger_coz(&a, 1.0, p.sahneler[si].kayma, &|x| x)?;
            }
            if yol.is_empty() {
                bail!("şekil yolu ver, ör. \"M100 100 L400 100\"");
            }
        }
        Icerik::Yagmur { guc } => {
            if let Some(a) = o.sayi("guc")? {
                *guc = a as f32;
            }
        }
        _ => {
            if kaynak.is_some() {
                bail!("bu katmanın içeriği kısa komutla değişmez");
            }
        }
    }

    // Yer: x,y nesnenin ortasıdır.
    let kayma = p.sahneler[si].kayma;
    let olcu = olculer(&k.icerik, gw, gh);
    let (mw, mh, dx, dy) = olcu;
    let sekil_mi = matches!(k.icerik, Icerik::Sekil { .. } | Icerik::Yagmur { .. } | Icerik::Toz { .. });
    let yazi_mi = matches!(k.icerik, Icerik::Yazi { .. });
    let (x, y) = (o.al("x"), o.al("y"));
    if !sekil_mi {
        if yeni_mi {
            k.x = Anim::Sabit((varsayilan_yer.0 + dx) as f64);
            k.y = Anim::Sabit((varsayilan_yer.1 + dy) as f64);
        } else {
            // Boyut değişince orta nokta yerinde kalsın; stil verilince stilin yerine geçer.
            let fx = (dx - eski_olcu.2) as f64;
            let fy = (dy - eski_olcu.3) as f64;
            kaydir_anim(&mut k.x, fx);
            kaydir_anim(&mut k.y, fy);
            if stil.is_some() {
                k.y = Anim::Sabit((varsayilan_yer.1 + dy) as f64);
            }
        }
        k.merkez = if yazi_mi { [0.0, mh / 2.0] } else { [mw / 2.0, mh / 2.0] };
    }
    if let Some(v) = x {
        let d = if sekil_mi { 0.0 } else { dx as f64 };
        k.x = deger_coz(&v, gw as f64, kayma, &|a| a + d)?;
    }
    if let Some(v) = y {
        let d = if sekil_mi { 0.0 } else { dy as f64 };
        k.y = deger_coz(&v, gh as f64, kayma, &|a| a + d)?;
    }
    if let Some(v) = o.al("olcek") {
        let a = deger_coz(&v, 1.0, kayma, &|a| a)?;
        k.olcek_x = a.clone();
        k.olcek_y = a;
    }
    if let Some(v) = o.al("donme") {
        k.donme = deger_coz(&v, 360.0, kayma, &|a| a)?;
    }
    if let Some(v) = o.al("opaklik") {
        k.opaklik = deger_coz(&v, 1.0, kayma, &|a| a)?;
    }
    if let Some(v) = o.al("karisim") {
        k.karisim = serde_json::from_value(serde_json::Value::String(sade(&v))).map_err(|_| anyhow!("karisim: normal, ekran, carp, ekle"))?;
    }
    if let Some(v) = o.al("ekran") {
        k.ekran = v != "hayir";
    }
    if let Some(v) = o.al("gir") {
        k.davranislar.retain(|d| !matches!(d, Davranis::Gir { .. }));
        if v != "yok" {
            let (ad, t, sure) = gecis_coz(&v, &["belir", "yuksel", "in", "soldan", "sagdan", "patla", "buyu"])?;
            k.davranislar.push(Davranis::Gir { ad, t, sure });
        }
    }
    if let Some(v) = o.al("cik") {
        k.davranislar.retain(|d| !matches!(d, Davranis::Cik { .. }));
        if v != "yok" {
            let (ad, t, sure) = gecis_coz(&v, &["belir", "asagi", "yukari", "sola", "saga", "kucul"])?;
            k.davranislar.push(Davranis::Cik { ad, t, sure });
        }
    }
    if let Some(v) = o.al("hareket") {
        k.davranislar.retain(|d| !matches!(d, Davranis::Hareket { .. }));
        if v != "yok" {
            let (ad, guc) = hareket_coz(&v)?;
            k.davranislar.push(Davranis::Hareket { ad, guc });
        }
    }
    if o.bayrak("gizle") {
        k.gorunur = false;
    }
    if o.bayrak("goster") {
        k.gorunur = true;
    }
    let sira = o.al("sira");
    o.bitti()?;

    let l = &mut p.sahneler[si].katmanlar;
    let i = match mevcut {
        Some(i) => {
            l[i] = k;
            i
        }
        None if kid == "arka" => {
            l.insert(0, k);
            0
        }
        None => {
            l.push(k);
            l.len() - 1
        }
    };
    if let Some(v) = sira {
        let n = l.len() - 1;
        let hedef = match v.as_str() {
            "ust" => n,
            "alt" => 0,
            x => x.parse::<usize>().context("sira: ust, alt ya da sayı")?.min(n),
        };
        let k = l.remove(i);
        l.insert(hedef, k);
    }
    s.dokun(sid);
    Ok(())
}

fn kaydir_anim(a: &mut Anim, fark: f64) {
    match a {
        Anim::Sabit(v) => *v += fark,
        Anim::Anahtarlar(k) => k.iter_mut().for_each(|x| x.d += fark),
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn calis(p: &mut Proje, m: &str) -> Result<Sonuc> {
        let d = std::env::temp_dir();
        calistir(p, &Dis { dizin: &d, proje_bul: &|_| None }, m)
    }

    #[test]
    fn sahne_yazi_ve_kaydirma() {
        let mut p = Proje::bos("d", 1080, 1920, 30.0);
        calis(&mut p, "sahne a 4\narka a #101020\nyazi a/baslik \"İlk Şark Ekspresi\" stil=baslik\nsahne b 3\nsahne a 6").unwrap();
        assert_eq!(p.sahneler[1].bas, 6.0);
        let k = &p.sahneler[0].katmanlar;
        assert_eq!(k[0].id, "arka");
        assert!(matches!(k[1].davranislar[0], Davranis::Gir { .. }));
        // x,y orta noktadır; güncellemede orta korunur.
        calis(&mut p, "a/baslik y=50% boyut=120").unwrap();
        let Icerik::Yazi { metin, boyut, .. } = &p.sahneler[0].katmanlar[1].icerik else { panic!() };
        let satir = metin.split('\n').count() as f32;
        assert!((p.sahneler[0].katmanlar[1].y.deger(0.0) as f32 - (960.0 - satir * boyut * 0.6)).abs() < 0.5);
    }

    #[test]
    fn hata_hicbir_seyi_degistirmez() {
        let mut p = Proje::bos("d", 1920, 1080, 30.0);
        calis(&mut p, "sahne a 4").unwrap();
        let e = calis(&mut p, "sahne b 2\nyazi a/x \"m\" renkk=#fff").unwrap_err().to_string();
        assert!(e.contains("renkk") && e.starts_with("2. satır"), "{e}");
        assert_eq!(p.sahneler.len(), 1);
    }

    #[test]
    fn bagla_komutu_ve_hatalar() {
        let mut p = Proje::bos("d", 1920, 1080, 30.0);
        calis(&mut p, "sahne a 4\nrenk a/govde #ffffff\nrenk a/el #ff0000\nbagla a/el a/govde dx=10 dy=-5").unwrap();
        assert_eq!(p.sahneler[0].katmanlar[1].bagli, Some(Bagli { hedef: "govde".into(), dx: 10.0, dy: -5.0 }));
        calis(&mut p, "bagla a/el yok").unwrap();
        assert!(p.sahneler[0].katmanlar[1].bagli.is_none());
        assert!(calis(&mut p, "sahne b 2\nrenk b/x #fff\nbagla a/el b/x").is_err(), "farklı sahne reddedilmeli");
        assert!(calis(&mut p, "bagla a/el a/yok").is_err(), "olmayan hedef reddedilmeli");
    }

    #[test]
    fn efekt_ayari_turkce_adla() {
        let mut p = Proje::bos("d", 1920, 1080, 30.0);
        calis(&mut p, "sahne a 4\nefekt a/isik parilti guc=1.5 esik=0.4").unwrap();
        let Icerik::Efekt { deger, .. } = &p.sahneler[0].katmanlar[0].icerik else { panic!() };
        assert_eq!(&deger[..2], &[1.5, 0.4]);
        calis(&mut p, "a/isik guc=0.5 sira=alt\nsil a/isik").unwrap();
        assert!(p.sahneler[0].katmanlar.is_empty());
    }
}
