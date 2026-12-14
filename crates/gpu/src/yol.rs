//! Vektör yolları üçgenlere böler (lyon).

use lyon_tessellation::math::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::{BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, LineCap, LineJoin, StrokeOptions, StrokeTessellator, StrokeVertex, VertexBuffers};
use raven_sahne::YolKomut;

fn yol(komutlar: &[YolKomut]) -> Path {
    let mut b = Path::builder();
    let mut acik = false;
    let mut son = point(0.0, 0.0);
    let mut bas = son;
    for k in komutlar {
        if let YolKomut::M(x, y) = *k {
            if acik {
                b.end(false);
            }
            son = point(x, y);
            bas = son;
            b.begin(son);
            acik = true;
            continue;
        }
        if matches!(k, YolKomut::Z) {
            if acik {
                b.end(true);
                acik = false;
                son = bas;
            }
            continue;
        }
        if !acik {
            b.begin(son);
            bas = son;
            acik = true;
        }
        match *k {
            YolKomut::L(x, y) => {
                son = point(x, y);
                b.line_to(son);
            }
            YolKomut::Q(cx, cy, x, y) => {
                son = point(x, y);
                b.quadratic_bezier_to(point(cx, cy), son);
            }
            YolKomut::C(ax, ay, bx, by, x, y) => {
                son = point(x, y);
                b.cubic_bezier_to(point(ax, ay), point(bx, by), son);
            }
            YolKomut::M(..) | YolKomut::Z => {}
        }
    }
    if acik {
        b.end(false);
    }
    b.build()
}

fn ac(v: VertexBuffers<[f32; 2], u32>) -> Vec<[f32; 2]> {
    v.indices.iter().map(|&i| v.vertices[i as usize]).collect()
}

pub fn dolgu(komutlar: &[YolKomut], tolerans: f32) -> Vec<[f32; 2]> {
    let mut cikti: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    let ayar = FillOptions::tolerance(tolerans.max(0.01)).with_fill_rule(FillRule::NonZero);
    let _ = FillTessellator::new().tessellate_path(&yol(komutlar), &ayar, &mut BuffersBuilder::new(&mut cikti, |v: FillVertex| v.position().to_array()));
    ac(cikti)
}

pub fn cizgi(komutlar: &[YolKomut], kalinlik: f32, yuvarlak: bool, tolerans: f32) -> Vec<[f32; 2]> {
    let mut cikti: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    let mut ayar = StrokeOptions::tolerance(tolerans.max(0.01)).with_line_width(kalinlik);
    if yuvarlak {
        ayar = ayar.with_line_cap(LineCap::Round).with_line_join(LineJoin::Round);
    }
    let _ = StrokeTessellator::new().tessellate_path(&yol(komutlar), &ayar, &mut BuffersBuilder::new(&mut cikti, |v: StrokeVertex| v.position().to_array()));
    ac(cikti)
}
