//! Pencere açmadan arayüzü ekran kartında çizip PNG yapar. Yapay zekâ arayüzü böyle kontrol eder, kullanıcının
//! ekranına dokunmadan. Seçenekler: `<cikti.png> [--proje p] [--an sn] [--boyut 1600x940] [--oynat sn] [--katman id]`
//! `--acilis sn`: açılış animasyonunun o anını çizer; yanına en uzun kare süresini yazar.

use super::{Raven, SESSIZ, aygit_tanimi};
use anyhow::{Context, Result};
use eframe::egui::{self, mutex::RwLock};
use eframe::egui_wgpu::{RenderState, Renderer, RendererOptions, ScreenDescriptor};
use eframe::wgpu;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

pub fn calistir(a: &[String]) -> Result<()> {
    let cikti = PathBuf::from(a.first().context("çıktı dosyası ver")?);
    let secenek = |ad: &str| a.iter().position(|x| x == ad).and_then(|i| a.get(i + 1)).cloned();
    let proje = secenek("--proje").map(PathBuf::from);
    let an: Option<f64> = secenek("--an").and_then(|v| v.parse().ok());
    let oynat: f64 = secenek("--oynat").and_then(|v| v.parse().ok()).unwrap_or(0.0);
    // `--surukle x1,y1,x2,y2`: bas, sürükle, bırak.
    let surukle: Option<[f32; 4]> = secenek("--surukle").and_then(|v| v.split(',').map(|a| a.parse().ok()).collect::<Option<Vec<f32>>>()?.try_into().ok());
    // `--fare x,y`: imleç oradaymış gibi (üstüne gelme hareketlerini görmek için).
    let fare: Option<egui::Pos2> = secenek("--fare").and_then(|v| v.split_once(',').and_then(|(a, b)| Some(egui::pos2(a.parse().ok()?, b.parse().ok()?))));
    let (w, h) = secenek("--boyut")
        .and_then(|v| v.split_once('x').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))))
        .unwrap_or((1600u32, 940u32));
    SESSIZ.store(true, Ordering::Relaxed);

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle().with_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() }))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&aygit_tanimi()))?;
    let bicim = wgpu::TextureFormat::Rgba8Unorm;
    let renderer = Arc::new(RwLock::new(Renderer::new(&device, bicim, RendererOptions::default())));
    let rs = RenderState { adapter, available_adapters: vec![], instance, device: device.clone(), queue: queue.clone(), target_format: bicim, renderer: renderer.clone() };

    let ctx = egui::Context::default();
    let mut raven = Raven::kur(&ctx, rs, proje);
    let acilis: Option<f64> = secenek("--acilis").and_then(|v| v.parse().ok());
    if acilis.is_none() {
        raven.acilis = None;
    }
    let hedef = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: bicim,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let hedef_v = hedef.create_view(&Default::default());
    let ekran = ScreenDescriptor { size_in_pixels: [w, h], pixels_per_point: 1.0 };
    let bas = Instant::now();
    let mut kare_sureleri = Vec::new();
    // Yüklemeler ve küçük resimler gelsin diye bir süre kare çizilir.
    let toplam = if fare.is_some() { 7.0 } else { 3.0 + oynat };
    let (mut gidildi, mut oynuyor) = (false, false);
    let mut asama = 0;
    loop {
        match acilis {
            Some(h) if raven.acilis.as_ref().is_none_or(|a| a.t >= h) => break,
            None if bas.elapsed().as_secs_f64() >= toplam => break,
            _ => {}
        }
        let gecen = bas.elapsed().as_secs_f64();
        if !gidildi && gecen > 0.3 {
            gidildi = true;
            if let Some(d) = &mut raven.duzenleyici {
                d.ses = None; // ses çalınmaz
                if let Some(t) = an {
                    d.git(t);
                    d.cizelge.gorunur_yap(t);
                }
                if let Some(k) = secenek("--katman") {
                    d.secili = Some(k);
                }
            }
        }
        if !oynuyor && oynat > 0.0 && gecen > 1.5 {
            oynuyor = true;
            if let Some(d) = &mut raven.duzenleyici {
                d.oynat();
            }
        }
        let k = Instant::now();
        let mut girdi = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32))), time: Some(gecen), ..Default::default() };
        if let Some(f) = fare.filter(|_| gecen > 1.2) {
            girdi.events.push(egui::Event::PointerMoved(f));
        }
        if let Some([x1, y1, x2, y2]) = surukle {
            let bas_p = egui::pos2(x1, y1);
            let tus = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            // 1.2 sn'de basılır, yarım saniyede hedefe sürüklenip bırakılır.
            if gecen > 1.2 && asama == 0 {
                girdi.events.extend([egui::Event::PointerMoved(bas_p), tus(bas_p, true)]);
                asama = 1;
            } else if asama == 1 {
                let u = ((gecen - 1.3) / 0.5).clamp(0.0, 1.0) as f32;
                let su_an = bas_p + (egui::pos2(x2, y2) - bas_p) * u;
                girdi.events.push(egui::Event::PointerMoved(su_an));
                if gecen > 2.0 {
                    girdi.events.push(tus(su_an, false));
                    asama = 2;
                }
            }
        }
        let mut cikan = ctx.run_ui(girdi, |ui| raven.kare(ui));
        let isler = ctx.tessellate(cikan.shapes, cikan.pixels_per_point);
        {
            let mut r = renderer.write();
            for (id, farklar) in &cikan.textures_delta.set {
                for fark in farklar {
                    r.update_texture(&device, &queue, *id, fark);
                }
            }
            let mut enc = device.create_command_encoder(&Default::default());
            let mut ek = r.update_buffers(&device, &queue, &mut enc, &isler, &ekran);
            {
                let mut rp = enc
                    .begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: None,
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &hedef_v,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.04, g: 0.043, b: 0.07, a: 1.0 }), store: wgpu::StoreOp::Store },
                        })],
                        ..Default::default()
                    })
                    .forget_lifetime();
                r.render(&mut rp, &isler, &ekran);
            }
            ek.push(enc.finish());
            queue.submit(ek);
            for id in &cikan.textures_delta.free {
                r.free_texture(id);
            }
            cikan.textures_delta.clear();
        }
        device.poll(wgpu::PollType::wait_indefinitely())?;
        if oynuyor || acilis.is_some() {
            kare_sureleri.push(k.elapsed().as_secs_f64() * 1000.0);
        }
        std::thread::sleep(Duration::from_millis(16).saturating_sub(k.elapsed()));
    }

    let satir = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let tampon = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (satir * h) as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        hedef.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &tampon, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(satir), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    queue.submit([enc.finish()]);
    tampon.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::PollType::wait_indefinitely())?;
    let veri = tampon.slice(..).get_mapped_range()?;
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for s in veri.chunks_exact(satir as usize) {
        rgba.extend_from_slice(&s[..(w * 4) as usize]);
    }
    for p in rgba.chunks_exact_mut(4) {
        p[3] = 255;
    }
    image::RgbaImage::from_raw(w, h, rgba).context("boyut")?.save(&cikti)?;
    // Ölçüm: kare süreleri (ekrana yazılamadığı için dosyanın yanına).
    if acilis.is_some() && !kare_sureleri.is_empty() {
        let ilk = kare_sureleri.remove(0);
        let en_uzun = kare_sureleri.iter().fold(0.0f64, |a, &b| a.max(b));
        let gec = kare_sureleri.iter().filter(|&&v| v > 20.0).count();
        std::fs::write(cikti.with_extension("txt"), format!("açılış: ilk kare {ilk:.0} ms, sonraki {} kare, en uzun {en_uzun:.1} ms, 20 ms'yi aşan {gec}
", kare_sureleri.len()))?;
    } else if !kare_sureleri.is_empty() {
        kare_sureleri.sort_by(f64::total_cmp);
        let ort = kare_sureleri.iter().sum::<f64>() / kare_sureleri.len() as f64;
        let rapor = format!(
            "oynatma: {} kare, ortalama {:.1} ms, en kötü %95 {:.1} ms, doku belleği {} MB\n",
            kare_sureleri.len(),
            ort,
            kare_sureleri[kare_sureleri.len() * 95 / 100],
            raven.cizici.bellek() >> 20
        );
        std::fs::write(cikti.with_extension("txt"), rapor)?;
    }
    Ok(())
}
