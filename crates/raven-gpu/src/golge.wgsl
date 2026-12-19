// Tek gölgelendirici: her çizim türü `tur` ile seçilir. Renkler ön çarpımlı alfa, karıştırma gamma uzayında
// (tarayıcı ve After Effects gibi).

struct Ortam { boyut: vec2<f32>, bos: vec2<f32> }

struct P {
    renk: vec4<f32>,
    a: vec4<f32>,          // geçiş noktaları / maske / su alanı
    b: vec4<f32>,          // öğe boyutu (xy), ek (zw)
    m: vec4<f32>,          // maske değerleri
    sayi: vec4<u32>,       // tur, maske türü, durak sayısı, renk durağı sayısı
    deger: vec4<f32>,      // opaklık, parlaklık, ikinci resim ağırlığı, bulanıklık adımı
    yer: array<vec4<f32>, 2>,
    alfa: array<vec4<f32>, 2>,
    ryer: array<vec4<f32>, 2>,
    r: array<vec4<f32>, 6>,
}

@group(0) @binding(0) var<uniform> ortam: Ortam;
@group(0) @binding(1) var<storage, read> ps: array<P>;
@group(0) @binding(2) var orn: sampler;
@group(1) @binding(0) var t0: texture_2d<f32>;
@group(1) @binding(1) var t1: texture_2d<f32>;

struct V {
    @builtin(position) yer: vec4<f32>,
    @location(0) loc: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) ek: vec4<f32>,
    @location(3) @interpolate(flat) no: u32,
}

@vertex
fn kose(@location(0) poz: vec2<f32>, @location(1) loc: vec2<f32>, @location(2) uv: vec2<f32>,
        @location(3) ek: vec4<f32>, @location(4) no: u32) -> V {
    var o: V;
    o.yer = vec4<f32>(poz.x / ortam.boyut.x * 2.0 - 1.0, 1.0 - poz.y / ortam.boyut.y * 2.0, 0.0, 1.0);
    o.loc = loc;
    o.uv = uv;
    o.ek = ek;
    o.no = no;
    return o;
}

fn dort(v: array<vec4<f32>, 2>, i: u32) -> f32 {
    return v[i / 4u][i % 4u];
}

fn maske_degeri(no: u32, t: f32) -> f32 {
    let n = ps[no].sayi.z;
    if (t <= dort(ps[no].yer, 0u)) { return dort(ps[no].alfa, 0u); }
    for (var i = 1u; i < n; i++) {
        let y1 = dort(ps[no].yer, i);
        if (t <= y1) {
            let y0 = dort(ps[no].yer, i - 1u);
            return mix(dort(ps[no].alfa, i - 1u), dort(ps[no].alfa, i), (t - y0) / max(1e-6, y1 - y0));
        }
    }
    return dort(ps[no].alfa, n - 1u);
}

fn gecis_rengi(no: u32, t: f32) -> vec4<f32> {
    let n = ps[no].sayi.w;
    if (t <= dort(ps[no].ryer, 0u)) { return ps[no].r[0]; }
    for (var i = 1u; i < n; i++) {
        let y1 = dort(ps[no].ryer, i);
        if (t <= y1) {
            let y0 = dort(ps[no].ryer, i - 1u);
            return mix(ps[no].r[i - 1u], ps[no].r[i], (t - y0) / max(1e-6, y1 - y0));
        }
    }
    return ps[no].r[n - 1u];
}

// Boya: 0 düz renk, 1 doğrusal geçiş, 2 daire geçişi (b.z ile seçilir).
fn boya(no: u32, loc: vec2<f32>) -> vec4<f32> {
    let kip = u32(ps[no].b.z);
    if (kip == 0u) { return ps[no].renk; }
    let a = ps[no].a;
    if (kip == 1u) {
        let d = a.zw - a.xy;
        return gecis_rengi(no, clamp(dot(loc - a.xy, d) / max(1e-6, dot(d, d)), 0.0, 1.0));
    }
    return gecis_rengi(no, clamp(length((loc - a.xy) / max(a.zw, vec2<f32>(1e-3))), 0.0, 1.0));
}

fn yumusak(a: f32, b: f32, x: f32) -> f32 {
    let u = clamp((x - a) / (b - a), 0.0, 1.0);
    return u * u * (3.0 - 2.0 * u);
}

// Su: resim yatay şeritler halinde dalgalanır. a = x0 x1 y0 y1, b = en boy genlik zaman, m.x = tam
fn su(no: u32, loc: vec2<f32>) -> vec4<f32> {
    let a = ps[no].a;
    let en = ps[no].b.x;
    let boy = ps[no].b.y;
    let gen = ps[no].b.z;
    let t = ps[no].b.w;
    let tam = ps[no].m.x > 0.5;
    let y0 = a.z;
    let y1 = a.w;
    var kx = loc.x;
    if (tam) {
        if (loc.y >= y0) {
            let s = y0 + floor((loc.y - y0) / 3.0) * 3.0;
            let d = (s - y0) / max(1.0, boy - y0);
            let dx = (0.35 + gen * d) * (0.65 * sin(s * (0.19 - 0.09 * d) + t * 1.9) + 0.35 * sin(s * 0.047 - t * 1.15));
            kx = (loc.x - (dx - 4.0)) / (en + 8.0) * en;
        }
    } else {
        if (loc.y < y0 || loc.y >= y1) { return vec4<f32>(0.0); }
        let s = y0 + floor((loc.y - y0) / 3.0) * 3.0;
        let d = (s - y0) / max(1.0, y1 - y0);
        var g = gen * yumusak(0.0, 0.18, d) * (0.35 + 0.65 * d);
        if (y1 < boy) { g *= 1.0 - yumusak(0.82, 1.0, d); }
        kx = loc.x - g * (0.65 * sin(s * (0.19 - 0.09 * d) + t * 1.9) + 0.35 * sin(s * 0.047 - t * 1.15));
        if (kx < a.x || kx > a.y) { return vec4<f32>(0.0); }
    }
    return textureSampleLevel(t0, orn, vec2<f32>(kx / en, loc.y / boy), 0.0);
}

fn bulanik(no: u32, yer: vec2<f32>) -> vec4<f32> {
    let uv = yer / ortam.boyut;
    let yon = ps[no].a.xy / ortam.boyut;
    var toplam = vec4<f32>(0.0);
    var agirlik = 0.0;
    for (var i = -8; i <= 8; i++) {
        let w = exp(-f32(i * i) / 24.0);
        toplam += textureSampleLevel(t0, orn, uv + yon * f32(i), 0.0) * w;
        agirlik += w;
    }
    return toplam / agirlik;
}

// Küçültülen resim ve yazı bir düzey net örneklenir (fazla bulanmasın).
const KESKIN: f32 = -0.7;

@fragment
fn parca(g: V) -> @location(0) vec4<f32> {
    let no = g.no;
    let c0 = textureSampleBias(t0, orn, g.uv, KESKIN);
    let c1 = textureSampleBias(t1, orn, g.uv, KESKIN);
    let tur = ps[no].sayi.x;
    var c = vec4<f32>(0.0);
    switch tur {
        case 0u: { c = c0; }
        case 1u: { c = boya(no, g.loc); }
        case 2u: { c = mix(c0, c1, ps[no].deger.z); }
        case 3u: { c = textureSampleLevel(t0, orn, g.yer.xy / ortam.boyut, 0.0); }
        case 4u: {
            // yuvarlak uçlu parça: ek = p0 p1, uv = (kalınlık, alfa)
            let pa = g.loc - g.ek.xy;
            let ba = g.ek.zw - g.ek.xy;
            let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
            let px = max(ps[no].a.x, 1e-3);   // bir ekran pikselinin sahne karşılığı
            let al = clamp((g.uv.x * 0.5 - length(pa - ba * h)) / px + 0.5, 0.0, 1.0) * min(1.0, g.uv.x / px) * g.uv.y;
            c = ps[no].renk * al;
        }
        case 5u: {
            // yumuşak nokta: loc = merkezden uzaklık, uv.x = yarıçap, ek = renk
            let px = max(ps[no].a.x, 1e-3);
            let al = clamp((g.uv.x - length(g.loc)) / px + 0.5, 0.0, 1.0) * g.ek.a;
            c = vec4<f32>(g.ek.rgb * al, al);
        }
        case 6u: { c = su(no, g.loc); }
        case 7u: { c = boya(no, g.loc) * c0.a; }
        case 8u: { c = bulanik(no, g.yer.xy); }
        case 9u: {
            // eksik dosya: magenta dama (denetim yakalasın)
            let d = (i32(floor(g.loc.x / 40.0)) + i32(floor(g.loc.y / 40.0))) & 1;
            c = select(vec4<f32>(0.1, 0.0, 0.1, 1.0), vec4<f32>(1.0, 0.0, 1.0, 1.0), d == 0);
        }
        default: {}
    }
    var al = ps[no].deger.x;
    let mt = ps[no].sayi.y;
    if (mt == 1u) {
        al *= maske_degeri(no, length((g.loc - ps[no].m.xy) / max(ps[no].m.zw, vec2<f32>(1e-3))));
    } else if (mt == 2u) {
        al *= maske_degeri(no, dot(g.loc - ps[no].b.xy * 0.5, ps[no].m.xy) / max(ps[no].m.z, 1e-3) + 0.5);
    }
    return vec4<f32>(min(c.rgb * ps[no].deger.y, vec3<f32>(1.0)), c.a) * al;
}

// ───── NV12 dönüşümü (BT.709, sınırlı aralık) ─────
@vertex
fn tam_ekran(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

@group(0) @binding(0) var kaynak: texture_2d<f32>;

@fragment
fn nv12(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let b = textureDimensions(kaynak);
    let x = u32(p.x);
    let y = u32(p.y);
    let k = vec3<f32>(0.2126, 0.7152, 0.0722);
    if (y < b.y) {
        let c = textureLoad(kaynak, vec2<u32>(x, y), 0).rgb;
        return vec4<f32>((16.0 + 219.0 * dot(c, k)) / 255.0, 0.0, 0.0, 1.0);
    }
    let bx = (x / 2u) * 2u;
    let by = (y - b.y) * 2u;
    var c = textureLoad(kaynak, vec2<u32>(bx, by), 0).rgb + textureLoad(kaynak, vec2<u32>(bx + 1u, by), 0).rgb
          + textureLoad(kaynak, vec2<u32>(bx, by + 1u), 0).rgb + textureLoad(kaynak, vec2<u32>(bx + 1u, by + 1u), 0).rgb;
    c *= 0.25;
    let l = dot(c, k);
    var v = (c.b - l) / 1.8556;
    if ((x & 1u) == 1u) { v = (c.r - l) / 1.5748; }
    return vec4<f32>((128.0 + 224.0 * v) / 255.0, 0.0, 0.0, 1.0);
}
