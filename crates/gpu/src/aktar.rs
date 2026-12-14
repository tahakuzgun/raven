//! Render: kare ekran kartında NV12'ye çevrilir ve üç tamponlu sırayla geri okunur (ekran kartı beklemesin).

use crate::{Cizici, Hedef, tampon};
use anyhow::{Result, anyhow};
use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, channel};

const SIRA: usize = 3;

pub struct Aktarici {
    boru: wgpu::RenderPipeline,
    bag: wgpu::BindGroup,
    cikti: wgpu::Texture,
    cikti_v: wgpu::TextureView,
    tamponlar: Vec<wgpu::Buffer>,
    bekleyen: VecDeque<(usize, Receiver<Result<(), wgpu::BufferAsyncError>>)>,
    w: u32,
    h: u32,
    satir: u32,
    no: usize,
}

impl Aktarici {
    /// `hedef` çift sayılı en ve boyda olmalı.
    pub fn yeni(c: &Cizici, hedef: &Hedef) -> Aktarici {
        let d = &c.device;
        let (w, h) = (hedef.w, hedef.h);
        let modul = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(include_str!("golge.wgsl").into()) });
        let duzen = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                count: None,
            }],
        });
        let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&duzen)], immediate_size: 0 });
        let boru = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &modul, entry_point: Some("tam_ekran"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &modul,
                entry_point: Some("nv12"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::R8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let bag = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &duzen, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&hedef.view) }] });
        let cikti = d.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h * 3 / 2, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let cikti_v = cikti.create_view(&Default::default());
        let satir = w.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let tamponlar = (0..SIRA).map(|_| tampon(d, (satir * h * 3 / 2) as u64, wgpu::BufferUsages::MAP_READ)).collect();
        Aktarici { boru, bag, cikti, cikti_v, tamponlar, bekleyen: VecDeque::new(), w, h, satir, no: 0 }
    }

    /// Hedefteki kareyi sıraya koyar. Sıra dolduysa en eski karenin NV12 baytlarını döndürür.
    pub fn kare(&mut self, c: &Cizici) -> Result<Option<Vec<u8>>> {
        let sonuc = if self.bekleyen.len() == SIRA { self.al(c)? } else { None };
        let i = self.no % SIRA;
        self.no += 1;
        let mut enc = c.device.create_command_encoder(&Default::default());
        {
            let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &self.cikti_v, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                ..Default::default()
            });
            rp.set_pipeline(&self.boru);
            rp.set_bind_group(0, &self.bag, &[]);
            rp.draw(0..3, 0..1);
        }
        enc.copy_texture_to_buffer(
            self.cikti.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &self.tamponlar[i], layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.satir), rows_per_image: Some(self.h * 3 / 2) } },
            wgpu::Extent3d { width: self.w, height: self.h * 3 / 2, depth_or_array_layers: 1 },
        );
        c.queue.submit([enc.finish()]);
        let (tx, rx) = channel();
        self.tamponlar[i].slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.bekleyen.push_back((i, rx));
        Ok(sonuc)
    }

    /// Sıradaki en eski kare (bitirirken boşalana kadar çağır).
    pub fn al(&mut self, c: &Cizici) -> Result<Option<Vec<u8>>> {
        let Some((i, rx)) = self.bekleyen.pop_front() else { return Ok(None) };
        c.device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv()?.map_err(|e| anyhow!("kare okunamadı: {e}"))?;
        let mut v = Vec::with_capacity((self.w * self.h * 3 / 2) as usize);
        {
            let veri = self.tamponlar[i].slice(..).get_mapped_range()?;
            for s in veri.chunks_exact(self.satir as usize) {
                v.extend_from_slice(&s[..self.w as usize]);
            }
        }
        self.tamponlar[i].unmap();
        Ok(Some(v))
    }
}
