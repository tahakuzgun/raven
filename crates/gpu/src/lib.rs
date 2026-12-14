//! Ekran kartı çizicisi. Girdi `raven_sahne::Cizim` listesi, çıktı bir doku. Önizleme, kare alma ve MP4
//! aynı çiziciden geçer. Kare önbelleği yoktur: her kare istendiği anda çizilir.

use anyhow::{Context, Result};
use bytemuck::{Pod, Zeroable};
use raven_sahne::{Boya, Cizim, Hiza, Karisim, Maske, Mat, Renk, YolKomut};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod aktar;
mod doku;
mod efekt;
mod yol;

pub use aktar::Aktarici;
pub use doku::{Cozucu, pencresiz};
pub use efekt::{EfektTanimi, HAZIR as EFEKTLER};
pub use wgpu;

const BICIM: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const ORNEK: u32 = 4;
const MAKS_BORU: usize = 4;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Kose {
    poz: [f32; 2],
    loc: [f32; 2],
    uv: [f32; 2],
    ek: [f32; 4],
    no: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct P {
    renk: [f32; 4],
    a: [f32; 4],
    b: [f32; 4],
    m: [f32; 4],
    sayi: [u32; 4],
    deger: [f32; 4],
    yer: [[f32; 4]; 2],
    alfa: [[f32; 4]; 2],
    ryer: [[f32; 4]; 2],
    r: [[f32; 4]; 6],
}

impl P {
    fn yeni(tur: u32, opaklik: f32) -> P {
        let mut p = P::zeroed();
        p.sayi[0] = tur;
        p.deger = [opaklik, 1.0, 0.0, 0.0];
        p
    }
    fn maske(&mut self, m: &Option<Maske>, boyut: [f32; 2]) {
        let Some(m) = m else { return };
        let duraklar = match m {
            Maske::Daire { merkez, yaricap, duraklar } => {
                self.sayi[1] = 1;
                self.m = [merkez[0], merkez[1], yaricap[0], yaricap[1]];
                duraklar
            }
            Maske::Dogru { aci, duraklar } => {
                self.sayi[1] = 2;
                let (s, c) = aci.to_radians().sin_cos();
                self.m = [s, -c, (boyut[0] * s).abs() + (boyut[1] * c).abs(), 0.0];
                duraklar
            }
        };
        self.b[0] = boyut[0];
        self.b[1] = boyut[1];
        let n = duraklar.len().min(8);
        self.sayi[2] = n.max(1) as u32;
        for (i, d) in duraklar.iter().take(8).enumerate() {
            self.yer[i / 4][i % 4] = d[0];
            self.alfa[i / 4][i % 4] = d[1];
        }
    }
    fn boya(&mut self, b: &Boya) {
        let on = |c: &Renk| [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]];
        let duraklari = |d: &[(f32, Renk)], p: &mut P| {
            p.sayi[3] = d.len().clamp(1, 6) as u32;
            for (i, (yer, c)) in d.iter().take(6).enumerate() {
                p.ryer[i / 4][i % 4] = *yer;
                p.r[i] = on(c);
            }
        };
        match b {
            Boya::Renk(c) => {
                self.renk = on(c);
                self.b[2] = 0.0;
            }
            Boya::Gecis { p0, p1, duraklar } => {
                self.a = [p0[0], p0[1], p1[0], p1[1]];
                self.b[2] = 1.0;
                duraklari(duraklar, self);
            }
            Boya::DaireGecis { merkez, yaricap, duraklar } => {
                self.a = [merkez[0], merkez[1], yaricap[0], yaricap[1]];
                self.b[2] = 2.0;
                duraklari(duraklar, self);
            }
        }
    }
}

/// Çizim hedefi: çözülmüş doku ve 4 örnekli yardımcı yüzeyi.
pub struct Hedef {
    pub tex: wgpu::Texture,
    pub view: wgpu::TextureView,
    msaa: wgpu::TextureView,
    pub w: u32,
    pub h: u32,
    no: u64,
}

struct Parti {
    boru: usize,
    /// Efekt çizimi: kendi borusu ve bağlaması.
    efekt: Option<(wgpu::RenderPipeline, wgpu::BindGroup)>,
    dokular: wgpu::BindGroup,
    bas: u32,
    son: u32,
}

/// Bir çizim geçişi. `slot` 0 = asıl hedef, 1.. = grup tuvalleri, usize::MAX = bulanıklık ara tuvali.
struct Gecit {
    slot: usize,
    temizle: Option<Renk>,
    partiler: Vec<Parti>,
    /// Geçişten önce o anki görüntü efektlerin okuyacağı tuvale kopyalanır.
    kopyala: bool,
}

#[derive(Default)]
struct Cerceve {
    kose: Vec<Kose>,
    ps: Vec<P>,
    gecitler: Vec<Gecit>,
}

pub struct Cizici {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    borular: Vec<wgpu::RenderPipeline>,
    duzen0: wgpu::BindGroupLayout,
    duzen1: wgpu::BindGroupLayout,
    ornekleyici: wgpu::Sampler,
    ortam: wgpu::Buffer,
    kose_t: wgpu::Buffer,
    p_t: wgpu::Buffer,
    grup0: wgpu::BindGroup,
    bos: doku::Doku,
    coz: Cozucu,
    dokular: HashMap<String, doku::Doku>,
    yazilar: HashMap<(String, String, u32, u8), (doku::Doku, f32, f32)>,
    videolar: HashMap<String, doku::Video>,
    baglar: HashMap<(u64, u64), wgpu::BindGroup>,
    isciler: doku::Isciler,
    uyan: doku::Uyandir,
    efektler: efekt::Efektler,
    zemin: Option<efekt::Zemin>,
    fontlar: doku::Fontlar,
    slotlar: Vec<Hedef>,
    ara: Option<Hedef>,
    kare_no: u64,
    /// Doku belleği sınırı (bayt).
    pub butce: usize,
    pub eksikler: HashSet<String>,
}

fn karisim_durumu(i: usize) -> wgpu::BlendState {
    use wgpu::{BlendComponent as B, BlendFactor as F, BlendOperation as O};
    let b = |src, dst, op| B { src_factor: src, dst_factor: dst, operation: op };
    let ust = b(F::One, F::OneMinusSrcAlpha, O::Add);
    match i {
        0 => wgpu::BlendState { color: ust, alpha: ust },
        1 => wgpu::BlendState { color: b(F::One, F::OneMinusSrc, O::Add), alpha: ust },
        2 => wgpu::BlendState { color: b(F::Dst, F::OneMinusSrcAlpha, O::Add), alpha: ust },
        3 => {
            let e = b(F::One, F::One, O::Add);
            wgpu::BlendState { color: e, alpha: e }
        }
        _ => {
            let e = b(F::One, F::One, O::Max);
            wgpu::BlendState { color: e, alpha: e }
        }
    }
}

fn boru_no(k: Karisim) -> usize {
    match k {
        Karisim::Normal => 0,
        Karisim::Ekran => 1,
        Karisim::Carp => 2,
        Karisim::Ekle => 3,
    }
}

fn olcek_buyuklugu(m: Mat) -> f32 {
    let [a, b, c, d, ..] = m.0;
    (a * d - b * c).abs().sqrt().max(1e-4)
}

fn tampon(device: &wgpu::Device, boy: u64, kullanim: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor { label: None, size: boy, usage: kullanim | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
}

impl Cizici {
    /// Penceresiz kullanım (kare alma, render, denetim).
    pub fn basli() -> Result<Cizici> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() }))
            .context("ekran kartı bulunamadı")?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { label: Some("raven"), memory_hints: wgpu::MemoryHints::MemoryUsage, ..Default::default() }))?;
        Ok(Cizici::yeni(device, queue))
    }

    pub fn yeni(device: wgpu::Device, queue: wgpu::Queue) -> Cizici {
        let modul = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(include_str!("golge.wgsl").into()) });
        let tampon_girdisi = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let duzen0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                tampon_girdisi(0, wgpu::BufferBindingType::Uniform),
                wgpu::BindGroupLayoutEntry { visibility: wgpu::ShaderStages::FRAGMENT, ..tampon_girdisi(1, wgpu::BufferBindingType::Storage { read_only: true }) },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let doku_girdisi = |binding| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None };
        let duzen1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[doku_girdisi(0), doku_girdisi(1)] });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&duzen0), Some(&duzen1)], immediate_size: 0 });
        let oz = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Float32x4, 4 => Uint32];
        let borular = (0..=MAKS_BORU)
            .map(|i| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: None,
                    layout: Some(&pl),
                    vertex: wgpu::VertexState {
                        module: &modul,
                        entry_point: Some("kose"),
                        compilation_options: Default::default(),
                        buffers: &[Some(wgpu::VertexBufferLayout { array_stride: size_of::<Kose>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &oz })],
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: wgpu::MultisampleState { count: ORNEK, ..Default::default() },
                    fragment: Some(wgpu::FragmentState {
                        module: &modul,
                        entry_point: Some("parca"),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState { format: BICIM, blend: Some(karisim_durumu(i)), write_mask: wgpu::ColorWrites::ALL })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
            })
            .collect();
        let ornekleyici = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let ortam = tampon(&device, 16, wgpu::BufferUsages::UNIFORM);
        let kose_t = tampon(&device, 1 << 16, wgpu::BufferUsages::VERTEX);
        let p_t = tampon(&device, 1 << 16, wgpu::BufferUsages::STORAGE);
        let grup0 = grup0_yap(&device, &duzen0, &ortam, &p_t, &ornekleyici);
        let bos = doku::doku_yap(&device, &queue, 1, 1, &[&[255, 255, 255, 255]]);
        let uyan: doku::Uyandir = Arc::default();
        let cekirdek = std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(4).clamp(2, 6);
        let isciler = doku::Isciler::yeni(&device, &queue, &uyan, cekirdek);
        let efektler = efekt::Efektler::yeni(&device);
        Cizici {
            device,
            queue,
            borular,
            duzen0,
            duzen1,
            ornekleyici,
            ortam,
            kose_t,
            p_t,
            grup0,
            bos,
            coz: Arc::new(|_| None),
            dokular: HashMap::new(),
            yazilar: HashMap::new(),
            videolar: HashMap::new(),
            baglar: HashMap::new(),
            isciler,
            uyan,
            efektler,
            zemin: None,
            fontlar: doku::Fontlar::yeni(),
            slotlar: vec![],
            ara: None,
            kare_no: 0,
            butce: 700 << 20,
            eksikler: HashSet::new(),
        }
    }

    /// Proje değişince: kaynak adlarını çözen işlev. Eski dokular bırakılır.
    pub fn kaynak_ayarla(&mut self, coz: Cozucu) {
        self.coz = coz;
        self.unut();
    }

    /// Dosyalar diskte değiştiyse yeniden okunsun.
    pub fn unut(&mut self) {
        self.dokular.clear();
        self.yazilar.clear();
        self.videolar.clear();
        self.baglar.clear();
        self.eksikler.clear();
        self.efektler.unut();
        self.isciler.sifirla();
    }

    /// Arka planda bir yükleme bitince çağrılacak işlev (pencere yeniden çizsin).
    pub fn uyandirici(&mut self, f: Box<dyn Fn() + Send>) {
        if let Ok(mut u) = self.uyan.lock() {
            *u = Some(f);
        }
    }

    /// Derlenemeyen efektler (ad -> hata).
    pub fn efekt_hatalari(&self) -> &HashMap<String, String> {
        &self.efektler.hatalar
    }

    /// Doku ve tuval belleği (bayt).
    pub fn bellek(&self) -> usize {
        let doku: usize = self.dokular.values().map(|d| d.bayt).sum::<usize>() + self.yazilar.values().map(|d| d.0.bayt).sum::<usize>();
        let tuval: usize = self.slotlar.iter().chain(self.ara.iter()).map(|h| (h.w * h.h * 4 * (ORNEK + 1)) as usize).sum();
        doku + tuval
    }

    pub fn hedef(&mut self, w: u32, h: u32) -> Hedef {
        let yap = |ornek: u32, kullanim| {
            self.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: ornek,
                dimension: wgpu::TextureDimension::D2,
                format: BICIM,
                usage: kullanim,
                view_formats: &[],
            })
        };
        let tex = yap(1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC);
        let msaa = yap(ORNEK, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
        let view = tex.create_view(&Default::default());
        Hedef { tex, view, msaa, w, h, no: doku::yeni_no() }
    }

    /// Yakında gerekecek resimleri arka planda (sıranın sonuna) hazırlatır.
    pub fn onceden<'a>(&mut self, adlar: impl IntoIterator<Item = &'a str>) {
        self.topla();
        for ad in adlar {
            if !self.dokular.contains_key(ad)
                && !self.eksikler.contains(ad)
                && let Some(yol) = (self.coz)(ad)
            {
                self.isciler.iste(ad, yol, false);
            }
        }
    }

    fn al(&mut self, ad: String, d: Option<doku::Doku>) {
        match d {
            Some(mut d) => {
                d.son = self.kare_no;
                self.dokular.insert(ad, d);
            }
            None => {
                self.eksikler.insert(ad);
            }
        }
    }

    fn topla(&mut self) {
        for (ad, d) in self.isciler.hazir() {
            self.al(ad, d);
        }
    }

    /// Resimlerin hepsi hazır mı (istek açmadan bakar; küçük resimler için).
    pub fn hazir_mi(&mut self, cizimler: &[Cizim]) -> bool {
        self.topla();
        let mut adlar = Vec::new();
        for c in cizimler {
            c.kaynaklar(&mut adlar);
        }
        adlar.iter().all(|a| self.dokular.contains_key(*a) || self.eksikler.contains(*a) || (self.coz)(a).is_none())
    }

    /// Karede gerekenler hazır mı? Eksikleri sıranın başına koyar ve BEKLEMEZ. Dönen: (hazır, toplam).
    /// `sahne` ve `hedef_en` videonun hangi boyda çözüleceğini belirler.
    pub fn hazirlik(&mut self, cizimler: &[Cizim], sahne: [f32; 2], hedef_en: u32) -> (usize, usize) {
        self.topla();
        let mut adlar = Vec::new();
        for c in cizimler {
            c.kaynaklar(&mut adlar);
        }
        adlar.sort_unstable();
        adlar.dedup();
        let tut: HashSet<&str> = adlar.iter().copied().collect();
        self.isciler.bekleyenleri_at(&tut);
        let mut hazir = 0;
        let mut toplam = adlar.len();
        for ad in &adlar {
            if let Some(d) = self.dokular.get_mut(*ad) {
                d.son = self.kare_no + 1;
                hazir += 1;
            } else if self.eksikler.contains(*ad) {
                hazir += 1;
            } else if let Some(yol) = (self.coz)(ad) {
                self.isciler.iste(ad, yol, true);
            } else {
                self.eksikler.insert(ad.to_string());
                hazir += 1;
            }
        }
        let mut videolar = Vec::new();
        video_listesi(cizimler, hedef_en as f32 / sahne[0], &mut videolar);
        for (ad, t, en) in videolar {
            toplam += 1;
            if !self.videolar.contains_key(ad) {
                match (self.coz)(ad) {
                    Some(yol) => {
                        let v = doku::Video::ac(yol, &self.device, &self.queue, &self.uyan);
                        self.videolar.insert(ad.to_string(), v);
                    }
                    None => {
                        self.eksikler.insert(ad.to_string());
                        hazir += 1;
                        continue;
                    }
                }
            }
            if let Some(v) = self.videolar.get_mut(ad) {
                v.iste(t, en);
                hazir += v.hazir_mi() as usize;
            }
        }
        (hazir, toplam)
    }

    /// Gereken her şey gelene kadar bekler (render, kare alma).
    fn hazirla(&mut self, cizimler: &[Cizim], sahne: [f32; 2], hedef_en: u32) {
        loop {
            let (h, t) = self.hazirlik(cizimler, sahne, hedef_en);
            if h >= t {
                return;
            }
            if !self.isciler.yolda.is_empty() {
                if let Some((ad, d)) = self.isciler.bekle() {
                    self.al(ad, d);
                }
            } else {
                self.videolar.values().for_each(doku::Video::bekle);
            }
        }
    }

    fn bag(&mut self, no0: u64, v0: &wgpu::TextureView, no1: u64, v1: &wgpu::TextureView) -> wgpu::BindGroup {
        let (device, duzen) = (&self.device, &self.duzen1);
        self.baglar
            .entry((no0, no1))
            .or_insert_with(|| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: duzen,
                    entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(v0) }, wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(v1) }],
                })
            })
            .clone()
    }

    fn bos_bag(&mut self) -> wgpu::BindGroup {
        let v = self.bos.view.clone();
        self.bag(0, &v, 0, &v)
    }

    fn doku_bagi(&mut self, ad: &str, ikinci: Option<&str>) -> Option<wgpu::BindGroup> {
        let d = self.dokular.get(ad)?;
        let (n0, v0) = (d.no, d.view.clone());
        let (n1, v1) = match ikinci.and_then(|a| self.dokular.get(a)) {
            Some(d) => (d.no, d.view.clone()),
            None => (n0, v0.clone()),
        };
        Some(self.bag(n0, &v0, n1, &v1))
    }

    fn slot(&mut self, i: usize, w: u32, h: u32) {
        while self.slotlar.len() < i {
            let t = self.hedef(w, h);
            self.slotlar.push(t);
        }
    }

    /// Çizim listesini hedefe çizer. `sahne`: sahne boyutu (hedef daha küçük olabilir), `arka`: zemin rengi.
    pub fn ciz(&mut self, cizimler: &[Cizim], sahne: [f32; 2], hedef: &Hedef, arka: Renk) {
        self.kare_no += 1;
        if self.slotlar.first().is_some_and(|s| s.w != hedef.w || s.h != hedef.h) {
            self.slotlar.clear();
            self.ara = None;
            self.baglar.clear();
        }
        self.hazirla(cizimler, sahne, hedef.w);
        let s = Mat::olcekle(hedef.w as f32 / sahne[0], hedef.h as f32 / sahne[1]);
        let mut c = Cerceve::default();
        self.gecit(&mut c, 0, cizimler, Some(arka), s, (hedef.w, hedef.h));
        self.gonder(c, hedef);
        self.butceyi_uygula();
    }

    fn gecit(&mut self, c: &mut Cerceve, derinlik: usize, liste: &[Cizim], temizle: Option<Renk>, s: Mat, boy: (u32, u32)) {
        let mut g = Gecit { slot: derinlik, temizle, partiler: vec![], kopyala: false };
        self.ogeler(c, &mut g, derinlik, liste, s, boy);
        if g.temizle.is_some() || !g.partiler.is_empty() || g.kopyala {
            c.gecitler.push(g);
        }
    }

    /// Grup tuvaline geçmeden önce o ana kadarki parçaları ayrı geçit olarak kapatır.
    fn bol(c: &mut Cerceve, g: &mut Gecit) {
        if g.temizle.is_some() || !g.partiler.is_empty() || g.kopyala {
            c.gecitler.push(Gecit { slot: g.slot, temizle: g.temizle.take(), partiler: std::mem::take(&mut g.partiler), kopyala: std::mem::take(&mut g.kopyala) });
        }
    }

    fn ogeler(&mut self, c: &mut Cerceve, g: &mut Gecit, derinlik: usize, liste: &[Cizim], s: Mat, boy: (u32, u32)) {
        for oge in liste {
            match oge {
                Cizim::Resim { kaynak, mat, boyut, opaklik, karisim, maske, ikinci } => {
                    let ikinci_ad = ikinci.as_ref().map(|i| i.0.as_str());
                    let mut p = P::yeni(0, *opaklik);
                    p.maske(maske, *boyut);
                    let bag = match self.doku_bagi(kaynak, ikinci_ad) {
                        Some(b) => {
                            if let Some((_, w)) = ikinci {
                                p.sayi[0] = 2;
                                p.deger[2] = *w;
                            }
                            b
                        }
                        None => {
                            p.sayi[0] = 9;
                            p.deger[0] = 1.0;
                            self.bos_bag()
                        }
                    };
                    dortgen(c, g, boru_no(*karisim), bag, p, s.carp(*mat), [0.0, 0.0], *boyut);
                }
                Cizim::Video { kaynak, mat, boyut, opaklik, karisim, maske, .. } => {
                    let mut p = P::yeni(0, *opaklik);
                    p.maske(maske, *boyut);
                    let bag = match self.videolar.get(kaynak).and_then(doku::Video::doku) {
                        Some((n, v)) => self.bag(n, &v, n, &v),
                        None => {
                            p.sayi[0] = 9;
                            self.bos_bag()
                        }
                    };
                    dortgen(c, g, boru_no(*karisim), bag, p, s.carp(*mat), [0.0, 0.0], *boyut);
                }
                Cizim::Golge { ad, mat, boyut, deger, t, resim, opaklik, karisim } => {
                    let Some(boru) = self.efektler.boru(&self.device, ad, boru_no(*karisim), &self.coz) else { continue };
                    // Efekt o ana kadar çizilmiş görüntüyü okur: parçaları kapat, kopyala, sonra çiz.
                    Self::bol(c, g);
                    g.kopyala = true;
                    if self.zemin.as_ref().is_none_or(|z| z.w != boy.0 || z.h != boy.1) {
                        self.zemin = Some(self.efektler.zemin(&self.device, &self.ornekleyici, boy.0, boy.1));
                    }
                    let m = s.carp(*mat);
                    let px = olcek_buyuklugu(m);
                    let d = |i: usize| deger.get(i).copied().unwrap_or(0.0);
                    let veri: [f32; 14] = [boyut[0] * px, boyut[1] * px, *t, *opaklik, boy.0 as f32, boy.1 as f32, 0.0, 0.0, d(0), d(1), d(2), d(3), d(4), d(5)];
                    let mut tam = [0.0f32; 16];
                    tam[..14].copy_from_slice(&veri);
                    let ub = self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
                    self.queue.write_buffer(&ub, 0, bytemuck::cast_slice(&tam));
                    let resim_v = resim.as_ref().and_then(|a| self.dokular.get(a)).map_or_else(|| self.bos.view.clone(), |d| d.view.clone());
                    let zemin_v = self.zemin.as_ref().map(|z| z.tam.clone()).unwrap_or_else(|| self.bos.view.clone());
                    let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &self.efektler.duzen,
                        entries: &[
                            wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() },
                            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.ornekleyici) },
                            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&resim_v) },
                            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&zemin_v) },
                        ],
                    });
                    let bos = self.bos_bag();
                    let ps = P::yeni(0, 1.0);
                    dortgen(c, g, boru_no(*karisim), bos, ps, m, [0.0, 0.0], *boyut);
                    if let Some(p) = g.partiler.last_mut() {
                        p.efekt = Some((boru, bg));
                    }
                }
                Cizim::Dortgen { mat, boyut, boya, opaklik, karisim, maske } => {
                    let mut p = P::yeni(1, *opaklik);
                    p.maske(maske, *boyut);
                    p.boya(boya);
                    let bag = self.bos_bag();
                    dortgen(c, g, boru_no(*karisim), bag, p, s.carp(*mat), [0.0, 0.0], *boyut);
                }
                Cizim::Yol { mat, komutlar, dolgu, cizgi, opaklik, karisim } => {
                    let m = s.carp(*mat);
                    let tolerans = 0.2 / olcek_buyuklugu(m);
                    let bag = self.bos_bag();
                    if let Some(b) = dolgu {
                        let mut p = P::yeni(1, *opaklik);
                        p.boya(b);
                        ucgenler(c, g, boru_no(*karisim), bag.clone(), p, m, &yol::dolgu(komutlar, tolerans));
                    }
                    if let Some((b, kalinlik, yuvarlak)) = cizgi {
                        let mut p = P::yeni(1, *opaklik);
                        p.boya(b);
                        ucgenler(c, g, boru_no(*karisim), bag, p, m, &yol::cizgi(komutlar, *kalinlik, *yuvarlak, tolerans));
                    }
                }
                Cizim::Yazi { mat, metin, font, boyut, boya, hiza, opaklik, karisim } => {
                    let m = s.carp(*mat);
                    let px = (boyut * olcek_buyuklugu(m)).clamp(4.0, 400.0).round() as u32;
                    let h = match hiza {
                        Hiza::Sol => 0u8,
                        Hiza::Orta => 1,
                        Hiza::Sag => 2,
                    };
                    let anahtar = (font.clone(), metin.clone(), px, h);
                    if !self.yazilar.contains_key(&anahtar)
                        && let Some(r) = self.fontlar.ciz(metin, font, px as f32, h as f32 * 0.5, &self.coz)
                    {
                        let d = doku::doku_yap(&self.device, &self.queue, r.w, r.h, &[&r.rgba]);
                        self.yazilar.insert(anahtar.clone(), (d, r.ust, r.sol));
                    }
                    let Some((d, ust, sol)) = self.yazilar.get_mut(&anahtar).map(|(d, u, l)| {
                        d.son = self.kare_no;
                        ((d.no, d.view.clone(), d.w, d.h), *u, *l)
                    }) else {
                        continue;
                    };
                    let k = boyut / px as f32;
                    let mut p = P::yeni(7, *opaklik);
                    p.boya(boya);
                    let bag = self.bag(d.0, &d.1, d.0, &d.1);
                    dortgen(c, g, boru_no(*karisim), bag, p, m, [-sol * k, -ust * k], [d.2 as f32 * k, d.3 as f32 * k]);
                }
                Cizim::Su { kaynak, mat, alan, genlik, t, tam } => {
                    let Some(bag) = self.doku_bagi(kaynak, None) else { continue };
                    let sahne = [boy.0 as f32 / s.0[0], boy.1 as f32 / s.0[3]];
                    let mut p = P::yeni(6, 1.0);
                    p.a = *alan;
                    p.b = [sahne[0], sahne[1], *genlik, *t];
                    p.m[0] = if *tam { 1.0 } else { 0.0 };
                    dortgen(c, g, 0, bag, p, s.carp(*mat), [0.0, 0.0], sahne);
                }
                Cizim::Cizgiler { mat, parcalar, renk, opaklik, karisim, tek_ortu } => {
                    if parcalar.is_empty() {
                        continue;
                    }
                    let m = s.carp(*mat);
                    let bag = self.bos_bag();
                    let mut p = P::yeni(4, if *tek_ortu { 1.0 } else { *opaklik });
                    p.boya(&Boya::Renk(*renk));
                    p.a[0] = 1.0 / olcek_buyuklugu(m);
                    if *tek_ortu {
                        // Üst üste binen parçalar koyulaşmasın: ayrı tuvale en büyük değerle, sonra tek basış.
                        Self::bol(c, g);
                        self.slot(derinlik + 1, boy.0, boy.1);
                        let mut alt = Gecit { slot: derinlik + 1, temizle: Some([0.0; 4]), partiler: vec![], kopyala: false };
                        parcalari_ekle(c, &mut alt, MAKS_BORU, bag, p, m, parcalar);
                        c.gecitler.push(alt);
                        self.bas(c, g, derinlik + 1, *opaklik, boru_no(*karisim), 1.0, None, s, boy);
                    } else {
                        parcalari_ekle(c, g, boru_no(*karisim), bag, p, m, parcalar);
                    }
                }
                Cizim::Noktalar { mat, noktalar, karisim } => {
                    let m = s.carp(*mat);
                    let px = 1.0 / olcek_buyuklugu(m);
                    let bag = self.bos_bag();
                    let mut p = P::yeni(5, 1.0);
                    p.a[0] = px;
                    let no = c.ps.len() as u32;
                    c.ps.push(p);
                    let bas = c.kose.len() as u32;
                    for n in noktalar {
                        let [x, y, r, cr, cg, cb, ca] = *n;
                        let y_ = r + px;
                        for (dx, dy) in [(-y_, -y_), (y_, -y_), (-y_, y_), (-y_, y_), (y_, -y_), (y_, y_)] {
                            let (px_, py_) = m.nokta(x + dx, y + dy);
                            c.kose.push(Kose { poz: [px_, py_], loc: [dx, dy], uv: [r, 0.0], ek: [cr, cg, cb, ca], no });
                        }
                    }
                    parti(g, boru_no(*karisim), bag, bas, c.kose.len() as u32);
                }
                Cizim::Grup { icerik, opaklik, karisim, parlaklik, bulanik, taban, kirp } => {
                    let duz = *opaklik >= 0.999 && *karisim == Karisim::Normal && (*parlaklik - 1.0).abs() < 1e-4 && *bulanik <= 0.0 && taban.is_none() && kirp.is_none();
                    if duz {
                        self.ogeler(c, g, derinlik, icerik, s, boy);
                        continue;
                    }
                    Self::bol(c, g);
                    self.slot(derinlik + 1, boy.0, boy.1);
                    self.gecit(c, derinlik + 1, icerik, Some(taban.unwrap_or([0.0; 4])), s, boy);
                    if *bulanik > 0.0 {
                        self.bulaniklastir(c, derinlik + 1, bulanik * olcek_buyuklugu(s), boy);
                    }
                    self.bas(c, g, derinlik + 1, *opaklik, boru_no(*karisim), *parlaklik, *kirp, s, boy);
                }
            }
        }
    }

    /// `slot` tuvalini üsttekine basar.
    #[allow(clippy::too_many_arguments)]
    fn bas(&mut self, c: &mut Cerceve, g: &mut Gecit, slot: usize, opaklik: f32, boru: usize, parlaklik: f32, kirp: Option<(Mat, [f32; 2])>, s: Mat, boy: (u32, u32)) {
        let (no, v) = (self.slotlar[slot - 1].no, self.slotlar[slot - 1].view.clone());
        let bag = self.bag(no, &v, no, &v);
        let mut p = P::yeni(3, opaklik);
        p.deger[1] = parlaklik;
        let (m, b) = match kirp {
            Some((m, b)) => (s.carp(m), b),
            None => (Mat::BIRIM, [boy.0 as f32, boy.1 as f32]),
        };
        dortgen(c, g, boru, bag, p, m, [0.0, 0.0], b);
    }

    fn bulaniklastir(&mut self, c: &mut Cerceve, slot: usize, yaricap: f32, boy: (u32, u32)) {
        if self.ara.is_none() {
            self.ara = Some(self.hedef(boy.0, boy.1));
        }
        let ara = self.ara.as_ref().map(|h| (h.no, h.view.clone())).expect("ara tuval");
        let asil = (self.slotlar[slot - 1].no, self.slotlar[slot - 1].view.clone());
        let adim = (yaricap / 3.46).max(0.5);
        for (kaynak, hedef, yon) in [(asil, usize::MAX, [adim, 0.0]), (ara, slot, [0.0, adim])] {
            let bag = self.bag(kaynak.0, &kaynak.1, kaynak.0, &kaynak.1);
            let mut p = P::yeni(8, 1.0);
            p.a = [yon[0], yon[1], 0.0, 0.0];
            let mut g = Gecit { slot: hedef, temizle: Some([0.0; 4]), partiler: vec![], kopyala: false };
            dortgen(c, &mut g, 0, bag, p, Mat::BIRIM, [0.0, 0.0], [boy.0 as f32, boy.1 as f32]);
            c.gecitler.push(g);
        }
    }

    fn gonder(&mut self, c: Cerceve, hedef: &Hedef) {
        let kose_b = bytemuck::cast_slice::<Kose, u8>(&c.kose);
        let p_b = bytemuck::cast_slice::<P, u8>(&c.ps);
        if kose_b.len() as u64 > self.kose_t.size() {
            self.kose_t = tampon(&self.device, (kose_b.len() as u64).next_power_of_two(), wgpu::BufferUsages::VERTEX);
        }
        if p_b.len() as u64 > self.p_t.size() {
            self.p_t = tampon(&self.device, (p_b.len() as u64).next_power_of_two(), wgpu::BufferUsages::STORAGE);
            self.grup0 = grup0_yap(&self.device, &self.duzen0, &self.ortam, &self.p_t, &self.ornekleyici);
        }
        self.queue.write_buffer(&self.ortam, 0, bytemuck::cast_slice(&[hedef.w as f32, hedef.h as f32, 0.0, 0.0]));
        if !kose_b.is_empty() {
            self.queue.write_buffer(&self.kose_t, 0, kose_b);
            self.queue.write_buffer(&self.p_t, 0, p_b);
        }
        let mut enc = self.device.create_command_encoder(&Default::default());
        for g in &c.gecitler {
            let h = match g.slot {
                0 => hedef,
                usize::MAX => self.ara.as_ref().expect("ara tuval"),
                i => &self.slotlar[i - 1],
            };
            if g.kopyala
                && let Some(z) = &self.zemin
            {
                enc.copy_texture_to_texture(h.tex.as_image_copy(), z.tex.as_image_copy(), wgpu::Extent3d { width: z.w, height: z.h, depth_or_array_layers: 1 });
                self.efektler.kucult(&mut enc, z);
            }
            let yukle = match g.temizle {
                Some(r) => wgpu::LoadOp::Clear(wgpu::Color { r: (r[0] * r[3]) as f64, g: (r[1] * r[3]) as f64, b: (r[2] * r[3]) as f64, a: r[3] as f64 }),
                None => wgpu::LoadOp::Load,
            };
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &h.msaa, depth_slice: None, resolve_target: Some(&h.view), ops: wgpu::Operations { load: yukle, store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            rp.set_vertex_buffer(0, self.kose_t.slice(..));
            for p in &g.partiler {
                match &p.efekt {
                    Some((boru, bg)) => {
                        rp.set_pipeline(boru);
                        rp.set_bind_group(0, bg, &[]);
                    }
                    None => {
                        rp.set_pipeline(&self.borular[p.boru]);
                        rp.set_bind_group(0, &self.grup0, &[]);
                        rp.set_bind_group(1, &p.dokular, &[]);
                    }
                }
                rp.draw(p.bas..p.son, 0..1);
            }
        }
        self.queue.submit([enc.finish()]);
    }

    fn butceyi_uygula(&mut self) {
        if self.yazilar.len() > 300 {
            let sinir = self.kare_no.saturating_sub(2);
            self.yazilar.retain(|_, v| v.0.son >= sinir);
            self.baglar.clear();
        }
        let mut toplam: usize = self.dokular.values().map(|d| d.bayt).sum();
        if toplam <= self.butce {
            return;
        }
        let mut eskiler: Vec<(u64, String, usize)> = self.dokular.iter().filter(|(_, d)| d.son + 2 < self.kare_no).map(|(a, d)| (d.son, a.clone(), d.bayt)).collect();
        eskiler.sort_unstable();
        for (_, ad, bayt) in eskiler {
            if toplam <= self.butce {
                break;
            }
            self.dokular.remove(&ad);
            toplam -= bayt;
        }
        self.baglar.clear();
    }

    /// Hedefin RGBA baytları (kare alma ve denetim).
    pub fn oku(&mut self, h: &Hedef) -> Result<Vec<u8>> {
        let satir = (h.w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let t = tampon(&self.device, (satir * h.h) as u64, wgpu::BufferUsages::MAP_READ);
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            h.tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &t, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(satir), rows_per_image: Some(h.h) } },
            wgpu::Extent3d { width: h.w, height: h.h, depth_or_array_layers: 1 },
        );
        self.queue.submit([enc.finish()]);
        t.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        let veri = t.slice(..).get_mapped_range()?;
        let mut v = Vec::with_capacity((h.w * h.h * 4) as usize);
        for s in veri.chunks_exact(satir as usize) {
            v.extend_from_slice(&s[..(h.w * 4) as usize]);
        }
        Ok(v)
    }
}

/// Çizimdeki videolar: (kaynak, an, ekranda kapladığı genişlik).
fn video_listesi<'a>(liste: &'a [Cizim], olcek: f32, cikti: &mut Vec<(&'a str, f64, u32)>) {
    for c in liste {
        match c {
            Cizim::Video { kaynak, t, mat, boyut, .. } => cikti.push((kaynak, *t, (boyut[0] * olcek_buyuklugu(*mat) * olcek).ceil() as u32)),
            Cizim::Grup { icerik, .. } => video_listesi(icerik, olcek, cikti),
            _ => {}
        }
    }
}

fn grup0_yap(device: &wgpu::Device, duzen: &wgpu::BindGroupLayout, ortam: &wgpu::Buffer, p: &wgpu::Buffer, orn: &wgpu::Sampler) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: duzen,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ortam.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: p.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(orn) },
        ],
    })
}

/// Aynı boru ve dokuyla art arda gelen parçalar tek çizim çağrısında birleşir.
fn parti(g: &mut Gecit, boru: usize, dokular: wgpu::BindGroup, bas: u32, son: u32) {
    match g.partiler.last_mut() {
        Some(p) if p.efekt.is_none() && p.boru == boru && p.dokular == dokular && p.son == bas => p.son = son,
        _ => g.partiler.push(Parti { boru, efekt: None, dokular, bas, son }),
    }
}

#[allow(clippy::too_many_arguments)]
fn dortgen(c: &mut Cerceve, g: &mut Gecit, boru: usize, bag: wgpu::BindGroup, p: P, m: Mat, bas_yer: [f32; 2], boyut: [f32; 2]) {
    let no = c.ps.len() as u32;
    c.ps.push(p);
    let bas = c.kose.len() as u32;
    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)] {
        let loc = [bas_yer[0] + u * boyut[0], bas_yer[1] + v * boyut[1]];
        let (x, y) = m.nokta(loc[0], loc[1]);
        c.kose.push(Kose { poz: [x, y], loc, uv: [u, v], ek: [0.0; 4], no });
    }
    parti(g, boru, bag, bas, c.kose.len() as u32);
}

fn ucgenler(c: &mut Cerceve, g: &mut Gecit, boru: usize, bag: wgpu::BindGroup, p: P, m: Mat, noktalar: &[[f32; 2]]) {
    if noktalar.is_empty() {
        return;
    }
    let no = c.ps.len() as u32;
    c.ps.push(p);
    let bas = c.kose.len() as u32;
    c.kose.extend(noktalar.iter().map(|&loc| {
        let (x, y) = m.nokta(loc[0], loc[1]);
        Kose { poz: [x, y], loc, uv: [0.0; 2], ek: [0.0; 4], no }
    }));
    parti(g, boru, bag, bas, c.kose.len() as u32);
}

fn parcalari_ekle(c: &mut Cerceve, g: &mut Gecit, boru: usize, bag: wgpu::BindGroup, p: P, m: Mat, parcalar: &[[f32; 6]]) {
    let px = p.a[0];
    let no = c.ps.len() as u32;
    c.ps.push(p);
    let bas = c.kose.len() as u32;
    for s in parcalar {
        let [x0, y0, x1, y1, k, al] = *s;
        let (dx, dy) = (x1 - x0, y1 - y0);
        let boy = dx.hypot(dy);
        let (ex, ey) = if boy > 1e-5 { (dx / boy, dy / boy) } else { (1.0, 0.0) };
        let pay = k * 0.5 + 1.5 * px;
        let nokta = |u: f32, v: f32| [x0 + ex * u - ey * v, y0 + ey * u + ex * v];
        let k_ = [nokta(-pay, -pay), nokta(boy + pay, -pay), nokta(-pay, pay), nokta(boy + pay, pay)];
        for i in [0, 1, 2, 2, 1, 3] {
            let loc = k_[i];
            let (x, y) = m.nokta(loc[0], loc[1]);
            c.kose.push(Kose { poz: [x, y], loc, uv: [k, al], ek: [x0, y0, x1, y1], no });
        }
    }
    parti(g, boru, bag, bas, c.kose.len() as u32);
}

/// `YolKomut` listesini dışarıdan da kullanabilmek için.
pub fn yol_ucgenleri(komutlar: &[YolKomut]) -> Vec<[f32; 2]> {
    yol::dolgu(komutlar, 0.2)
}
