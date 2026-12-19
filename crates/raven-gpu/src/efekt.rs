//! Gölgelendirici efektleri (VFX). Efekt, altındaki görüntüyü (`zemin`) okuyup yeniden boyayabilir.
//! Hazır olanlar gömülü; proje klasöründeki `efekt/<ad>.wgsl` dosyaları kaydedildikçe canlı yenilenir.
//! Dosyada yalnız `fn efekt(uv: vec2<f32>, ekran: vec2<f32>) -> vec4<f32>` yazılır (ön çarpımlı renk).

use crate::doku::Cozucu;
use crate::{BICIM, Kose, ORNEK};
use std::collections::HashMap;
use std::time::{Instant, SystemTime};

pub use raven_sahne::{EfektTanimi, EFEKTLER as HAZIR};

fn gomulu(ad: &str) -> Option<&'static str> {
    Some(match ad {
        // Programın açılışı (menüde yok): kuzgun tüyü.
        "tuy" => include_str!("tuy.wgsl"),
        "parilti" => {
            "fn efekt(uv: vec2<f32>, ekran: vec2<f32>) -> vec4<f32> {
    let guc = e.d0.x; let esik = e.d0.y;
    let yayilma = e.d0.z * min(e.hedef.x, e.hedef.y) / 1080.0;
    let r = yayilma / e.hedef.x;
    let lod = clamp(log2(max(yayilma, 1.0) / 3.0), 0.0, 5.0);
    var t = vec3<f32>(0.0); var n = 0.0;
    for (var i = 0; i < 40; i++) {
        let a = f32(i) * 2.399963; let u = sqrt((f32(i) + 0.5) / 40.0);
        let o = vec2<f32>(cos(a), sin(a) * e.hedef.x / e.hedef.y) * u * r;
        let w = exp(-2.2 * u * u);
        t += max(zemin_bulanik(ekran + o, lod).rgb - vec3<f32>(esik), vec3<f32>(0.0)) / (1.0 - esik) * w; n += w;
    }
    return vec4<f32>(t / n * guc * 2.0, 0.0);
}"
        }
        "renk" => {
            "fn efekt(uv: vec2<f32>, ekran: vec2<f32>) -> vec4<f32> {
    var c = zemin(ekran).rgb * exp2(e.d0.x);
    c = (c - vec3<f32>(0.5)) * e.d0.y + vec3<f32>(0.5);
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = mix(vec3<f32>(l), c, e.d0.z);
    c *= vec3<f32>(1.0 + 0.14 * e.d0.w, 1.0, 1.0 - 0.14 * e.d0.w);
    c *= 1.0 - e.d1.x * smoothstep(0.35, 0.95, distance(uv, vec2<f32>(0.5)) * 1.3);
    return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}"
        }
        "dalga" => {
            "fn efekt(uv: vec2<f32>, ekran: vec2<f32>) -> vec4<f32> {
    let s = uv * e.d0.y;
    let n = vec2<f32>(gurultu(s + vec2<f32>(0.0, e.zaman * e.d0.z)), gurultu(s + vec2<f32>(17.3, -e.zaman * e.d0.z))) - vec2<f32>(0.5);
    let kenar = smoothstep(0.0, 0.08, uv.x) * smoothstep(0.0, 0.08, 1.0 - uv.x) * smoothstep(0.0, 0.08, uv.y) * smoothstep(0.0, 0.08, 1.0 - uv.y);
    return vec4<f32>(zemin(ekran + n * e.d0.x * kenar / e.boyut).rgb, 1.0);
}"
        }
        "ates" => {
            "fn efekt(uv: vec2<f32>, ekran: vec2<f32>) -> vec4<f32> {
    let t = e.zaman * e.d0.z;
    let p = vec2<f32>(uv.x * e.d0.y * e.boyut.x / e.boyut.y, uv.y * e.d0.y);
    let q = fbm(p + vec2<f32>(0.0, t));
    let n = fbm(p * 1.7 + vec2<f32>(q * 1.5, t * 2.1));
    let govde = 1.0 - abs(uv.x - 0.5) * 2.0;
    let a = clamp((n * 1.9 + govde * 0.9 - (1.0 - uv.y) * 1.7 - 0.45) * e.d0.x, 0.0, 1.0);
    let c = mix(vec3<f32>(0.75, 0.12, 0.02), vec3<f32>(1.0, 0.62, 0.12), smoothstep(0.15, 0.6, a));
    let c2 = mix(c, vec3<f32>(1.0, 0.95, 0.7), smoothstep(0.65, 1.0, a));
    return vec4<f32>(c2 * a, a * 0.55);
}"
        }
        "huzme" => {
            "fn efekt(uv: vec2<f32>, ekran: vec2<f32>) -> vec4<f32> {
    let kaynak = vec2<f32>(e.d0.y, e.d0.z); let esik = e.d1.x;
    var p = ekran; let adim = (kaynak - ekran) * e.d0.w / 48.0;
    var t = vec3<f32>(0.0); var w = 1.0;
    let sap = karma(ekran * 733.0);
    p += adim * sap;
    for (var i = 0; i < 48; i++) {
        t += max(zemin_bulanik(p, 2.0).rgb - vec3<f32>(esik), vec3<f32>(0.0)) * w;
        p += adim; w *= 0.955;
    }
    return vec4<f32>(t * e.d0.x / 12.0, 0.0);
}"
        }
        _ => return None,
    })
}

const BASLIK: &str = "struct Efekt { boyut: vec2<f32>, zaman: f32, opaklik: f32, hedef: vec2<f32>, bos: vec2<f32>, d0: vec4<f32>, d1: vec4<f32> }
@group(0) @binding(0) var<uniform> e: Efekt;
@group(0) @binding(1) var orn: sampler;
@group(0) @binding(2) var resim_t: texture_2d<f32>;
@group(0) @binding(3) var zemin_t: texture_2d<f32>;
fn zemin(p: vec2<f32>) -> vec4<f32> { return textureSampleLevel(zemin_t, orn, p, 0.0); }
fn zemin_bulanik(p: vec2<f32>, duzey: f32) -> vec4<f32> { return textureSampleLevel(zemin_t, orn, p, duzey); }
fn resim(p: vec2<f32>) -> vec4<f32> { return textureSampleLevel(resim_t, orn, p, 0.0); }
fn karma(p: vec2<f32>) -> f32 { return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453); }
fn gurultu(p: vec2<f32>) -> f32 {
    let i = floor(p); let f = fract(p); let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    return mix(mix(karma(i), karma(i + vec2<f32>(1.0, 0.0)), u.x), mix(karma(i + vec2<f32>(0.0, 1.0)), karma(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}
fn fbm(p: vec2<f32>) -> f32 {
    var q = p; var a = 0.5; var t = 0.0;
    for (var i = 0; i < 5; i++) { t += a * gurultu(q); q = q * 2.03 + vec2<f32>(11.7, 5.3); a *= 0.5; }
    return t;
}
";

const SON: &str = "
struct V { @builtin(position) yer: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) ekran: vec2<f32> }
@vertex fn kose(@location(0) poz: vec2<f32>, @location(2) uv: vec2<f32>) -> V {
    var o: V;
    o.yer = vec4<f32>(poz.x / e.hedef.x * 2.0 - 1.0, 1.0 - poz.y / e.hedef.y * 2.0, 0.0, 1.0);
    o.uv = uv;
    o.ekran = poz / e.hedef;
    return o;
}
@fragment fn parca(g: V) -> @location(0) vec4<f32> { return efekt(g.uv, g.ekran) * e.opaklik; }
";

/// Kaynağı derlemeden denetler; hata varsa satırıyla birlikte döner.
fn denetle(tam: &str) -> Result<(), String> {
    let modul = naga::front::wgsl::parse_str(tam).map_err(|e| e.emit_to_string(tam))?;
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
        .validate(&modul)
        .map(|_| ())
        .map_err(|e| e.emit_to_string(tam))
}

const KUCULT: &str = "@group(0) @binding(0) var kaynak: texture_2d<f32>;
@group(0) @binding(1) var orn: sampler;
struct V { @builtin(position) yer: vec4<f32>, @location(0) uv: vec2<f32> }
@vertex fn kose(@builtin(vertex_index) i: u32) -> V {
    var o: V;
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    o.yer = vec4<f32>(p * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    o.uv = p;
    return o;
}
@fragment fn parca(g: V) -> @location(0) vec4<f32> { return textureSampleLevel(kaynak, orn, g.uv, 0.0); }
";

/// Efektlerin okuduğu "o ana kadarki görüntü" ve yarı yarıya küçültülmüş kopyaları.
pub struct Zemin {
    pub tex: wgpu::Texture,
    pub tam: wgpu::TextureView,
    adimlar: Vec<(wgpu::BindGroup, wgpu::TextureView)>,
    pub w: u32,
    pub h: u32,
}

struct Kayit {
    boru: Option<wgpu::RenderPipeline>,
    degisme: Option<SystemTime>,
    bakildi: Instant,
}

pub struct Efektler {
    pub duzen: wgpu::BindGroupLayout,
    pl: wgpu::PipelineLayout,
    kucultucu: wgpu::RenderPipeline,
    kayitlar: HashMap<(String, usize), Kayit>,
    /// Derlenemeyen efektler (ad -> hata).
    pub hatalar: HashMap<String, String>,
}

impl Efektler {
    pub fn yeni(device: &wgpu::Device) -> Efektler {
        let tur = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty, count: None };
        let doku = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let duzen = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                tur(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
                tur(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                tur(2, doku),
                tur(3, doku),
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&duzen)], immediate_size: 0 });
        let modul = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(KUCULT.into()) });
        let kucultucu = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: None,
            vertex: wgpu::VertexState { module: &modul, entry_point: Some("kose"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &modul, entry_point: Some("parca"), compilation_options: Default::default(), targets: &[Some(BICIM.into())] }),
            multiview_mask: None,
            cache: None,
        });
        Efektler { duzen, pl, kucultucu, kayitlar: HashMap::new(), hatalar: HashMap::new() }
    }

    pub fn zemin(&self, device: &wgpu::Device, ornekleyici: &wgpu::Sampler, w: u32, h: u32) -> Zemin {
        let duzey = (32 - w.min(h).max(1).leading_zeros()).min(6);
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: duzey,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: BICIM,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let tek = |i: u32| tex.create_view(&wgpu::TextureViewDescriptor { base_mip_level: i, mip_level_count: Some(1), ..Default::default() });
        let adimlar = (1..duzey)
            .map(|i| {
                let kaynak = tek(i - 1);
                let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &self.kucultucu.get_bind_group_layout(0),
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&kaynak) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(ornekleyici) },
                    ],
                });
                (bg, tek(i))
            })
            .collect();
        let tam = tex.create_view(&Default::default());
        Zemin { tex, tam, adimlar, w, h }
    }

    /// Kopyalanan görüntünün küçük düzeylerini üretir.
    pub fn kucult(&self, enc: &mut wgpu::CommandEncoder, z: &Zemin) {
        for (bg, hedef) in &z.adimlar {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: hedef,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            rp.set_pipeline(&self.kucultucu);
            rp.set_bind_group(0, bg, &[]);
            rp.draw(0..3, 0..1);
        }
    }

    pub fn unut(&mut self) {
        self.kayitlar.clear();
        self.hatalar.clear();
    }

    pub fn boru(&mut self, device: &wgpu::Device, ad: &str, karisim: usize, coz: &Cozucu) -> Option<wgpu::RenderPipeline> {
        let anahtar = (ad.to_string(), karisim);
        let dosya = || coz(&format!("efekt/{ad}.wgsl"));
        if let Some(k) = self.kayitlar.get_mut(&anahtar) {
            if gomulu(ad).is_some() || k.bakildi.elapsed().as_millis() < 300 {
                return k.boru.clone();
            }
            k.bakildi = Instant::now();
            if dosya().and_then(|y| std::fs::metadata(y).and_then(|m| m.modified()).ok()) == k.degisme {
                return k.boru.clone();
            }
        }
        let yol = dosya();
        let degisme = yol.as_ref().and_then(|y| std::fs::metadata(y).and_then(|m| m.modified()).ok());
        let govde = gomulu(ad).map(str::to_string).or_else(|| yol.and_then(|y| std::fs::read_to_string(y).ok()));
        let boru = match govde {
            None => {
                self.hatalar.insert(ad.to_string(), format!("efekt bulunamadı: efekt/{ad}.wgsl"));
                None
            }
            Some(g) => {
                let tam = format!("{BASLIK}{}\n{SON}", g.trim_start_matches('\u{feff}'));
                match denetle(&tam) {
                    Err(h) => {
                        self.hatalar.insert(ad.to_string(), h);
                        // Eski çalışan sürüm ekranda kalsın.
                        self.kayitlar.get(&anahtar).and_then(|k| k.boru.clone())
                    }
                    Ok(()) => {
                        self.hatalar.remove(ad);
                        Some(self.kur(device, &tam, karisim))
                    }
                }
            }
        };
        self.kayitlar.insert(anahtar, Kayit { boru: boru.clone(), degisme, bakildi: Instant::now() });
        boru
    }

    fn kur(&self, device: &wgpu::Device, kaynak: &str, karisim: usize) -> wgpu::RenderPipeline {
        let modul = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(kaynak.into()) });
        let oz = wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Float32x4, 4 => Uint32];
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&self.pl),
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
                targets: &[Some(wgpu::ColorTargetState { format: BICIM, blend: Some(crate::karisim_durumu(karisim)), write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn hazir_efektler_gecerli() {
        for (ad, _, _) in HAZIR {
            let tam = format!("{BASLIK}{}\n{SON}", gomulu(ad).unwrap());
            if let Err(e) = denetle(&tam) {
                panic!("{ad}: {e}");
            }
        }
    }
}
