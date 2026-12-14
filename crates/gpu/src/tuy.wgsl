// Kuzgun tüyü: yakın plandan geri çekilen kamera; siyahın içinden geçen mavi-mor-turkuaz ışık.
const UC: f32 = 0.76;
const DIP: f32 = -0.66;

fn sap_y(x: f32) -> f32 {
    let u = clamp((x - DIP) / (UC - DIP), 0.0, 1.0);
    return -0.045 + 0.13 * (u - 0.46) * (u - 0.46);
}

fn zarf(u: f32) -> f32 {
    return smoothstep(0.09, 0.36, u) * pow(clamp((1.015 - u) / 0.40, 0.0, 1.0), 0.6);
}

fn yanar(h: f32) -> vec3<f32> {
    let mavi = vec3<f32>(0.14, 0.26, 0.86);
    let mor = vec3<f32>(0.46, 0.20, 0.80);
    let turkuaz = vec3<f32>(0.05, 0.62, 0.62);
    let k = fract(h) * 3.0;
    if (k < 1.0) { return mix(mavi, mor, smoothstep(0.0, 1.0, k)); }
    if (k < 2.0) { return mix(mor, turkuaz, smoothstep(0.0, 1.0, k - 1.0)); }
    return mix(turkuaz, mavi, smoothstep(0.0, 1.0, k - 2.0));
}

// Tüyün örttüğü pay (gölge için ucuz hâli).
fn ortu(q: vec2<f32>) -> f32 {
    let u = (q.x - DIP) / (UC - DIP);
    let d = q.y - sap_y(q.x);
    let ad = abs(d);
    let genis = select(0.096, 0.240, d > 0.0);
    let x0 = q.x - ad * select(1.25, 0.85, d > 0.0) - ad * ad * 1.6;
    let w = genis * zarf((x0 - DIP) / (UC - DIP) + 0.04);
    return (1.0 - smoothstep(w * 0.8, w * 1.1, ad)) * step(0.0, u) * step(u, 1.02);
}

fn efekt(uv: vec2<f32>, ekran: vec2<f32>) -> vec4<f32> {
    let t = e.zaman;
    let H = e.boyut.y;
    let ekr = (uv - vec2<f32>(0.5)) * vec2<f32>(e.boyut.x / H, 1.0);

    // Kamera: yakın plandan bütün tüye.
    let a = clamp(t / 2.45, 0.0, 1.0);
    let k = a * a * a * (a * (a * 6.0 - 15.0) + 10.0);
    let z = exp(mix(log(6.5), log(1.0), k)) * (1.0 - 0.012 * clamp(t - 2.45, 0.0, 2.0));
    let aci = mix(-0.42, -0.085, k);
    let odak = mix(vec2<f32>(0.02, 0.035), vec2<f32>(0.0, 0.0), k);
    let c = cos(aci); let s = sin(aci);
    let p = ekr / z;
    let q = vec2<f32>(c * p.x - s * p.y, s * p.x + c * p.y) + odak;
    let px = 1.0 / (H * z);

    // Zemin: koyu, tüyün arkasında hafif ışık ve düşen gölge.
    let r2 = dot((ekr - vec2<f32>(0.05, -0.05)) * vec2<f32>(0.7, 1.15), (ekr - vec2<f32>(0.05, -0.05)) * vec2<f32>(0.7, 1.15));
    var renk = vec3<f32>(0.026, 0.028, 0.046) + vec3<f32>(0.060, 0.052, 0.125) * exp(-r2 * 4.5);
    var golge = 0.0;
    for (var i = 0; i < 4; i++) {
        let o = vec2<f32>(f32(i % 2) - 0.5, f32(i / 2) - 0.5) * 0.03;
        golge += ortu(q + vec2<f32>(-0.012, -0.045) + o);
    }
    renk *= 1.0 - 0.14 * golge;

    let u = (q.x - DIP) / (UC - DIP);
    let sy = sap_y(q.x);
    let d = q.y - sy;
    let ad = abs(d);
    let alt = d > 0.0;

    // Lifler: saptan uca doğru yatık, hafif kıvrık.
    let egim = select(1.25, 0.85, alt);
    var x0 = q.x - ad * egim - ad * ad * 1.6;
    x0 += (gurultu(vec2<f32>(x0 * 34.0, ad * 21.0 + select(0.0, 7.0, alt))) - 0.5) * 0.011 * smoothstep(0.0, 0.08, ad);
    let N = 105.0;
    let b = x0 * N + select(0.0, 0.37, alt);
    let no = floor(b);
    let f = fract(b);
    let h1 = karma(vec2<f32>(no, select(1.3, 5.7, alt)));
    let h2 = karma(vec2<f32>(no, select(9.1, 3.9, alt)));
    let genis = select(0.096, 0.240, alt);
    let w = genis * zarf((x0 - DIP) / (UC - DIP) + 0.04) * (0.955 + 0.075 * h1);

    let lif_gor = smoothstep(1.6, 4.0, 1.0 / (N * px));
    let sirt = mix(0.62, pow(sin(f * 3.14159265), 0.55), lif_gor);

    // İnce kancacıklar: her lifin iki yanından çapraz.
    let yan = select(-1.0, 1.0, f > 0.5);
    let M = 330.0;
    let bb = (ad * 1.15 + x0 * 0.2 - yan * (f - 0.5) * 0.0105) * M;
    let tel_gor = smoothstep(2.2, 6.0, 1.0 / (M * px));
    let tel = mix(0.5, 0.5 + 0.5 * cos(bb * 6.28318 + h2 * 6.0), tel_gor);

    // Örtü: kenar, aralanan lifler, dipteki tüylenme.
    var o = 1.0 - smoothstep(w - 1.5 * px - 0.004, w + 1.5 * px, ad);
    let yarik = smoothstep(0.915, 1.0, h2);
    let uzak = smoothstep(0.35, 1.0, ad / max(w, 0.001));
    o *= 1.0 - yarik * uzak * smoothstep(0.30, 0.46, abs(f - 0.5)) ;
    let sacak = smoothstep(0.62, 1.0, ad / max(w, 0.001));
    o *= mix(1.0, smoothstep(0.02, 0.35, sin(f * 3.14159265) + tel * 0.25), sacak * lif_gor);
    let tuylu = 1.0 - smoothstep(0.13, 0.30, u);
    o *= mix(1.0, smoothstep(0.35, 0.75, gurultu(vec2<f32>(x0 * 90.0, ad * 60.0)) + 0.25 * sirt), tuylu);
    o *= step(0.0, u) * step(u, 1.02);

    // Işık: geçip giden geniş bir parıltı ve yerinde kalan hafif yansıma.
    let gec = mix(-1.35, 0.30, smoothstep(0.15, 3.0, t)) + 0.16 * max(t - 3.0, 0.0);
    let eks = q.x * 0.9 + d * 1.9 - gec;
    let isik = exp(-eks * eks / 0.070);
    let sabit_eks = q.x - 0.02 + d * 0.9;
    let sabit = exp(-sabit_eks * sabit_eks / 0.19) * select(0.65, 1.0, alt);
    let ton = ad * 3.4 + q.x * 0.55 + t * 0.06 + h1 * 0.045;
    let yan_renk = yanar(ton);

    var lif = vec3<f32>(0.042, 0.048, 0.086) * (0.55 + 0.55 * sirt) * (0.82 + 0.36 * h1);
    lif += yan_renk * (sabit * 0.55 + isik * 0.74 + 0.10) * sirt * sirt * (0.62 + 0.55 * tel) * (0.78 + 0.44 * h2);
    // Üst kenarda ince ışık çizgisi: tüy zeminden ayrılsın.
    lif += vec3<f32>(0.30, 0.36, 0.85) * smoothstep(0.72, 1.0, ad / max(w, 0.001)) * select(0.55, 0.12, alt) * sirt;
    lif += vec3<f32>(0.75, 0.82, 1.0) * pow(sirt, 7.0) * (isik * 0.20 + sabit * 0.05) * (0.6 + 0.8 * h2);
    lif *= mix(0.45, 1.0, smoothstep(0.0, 0.035, ad));
    // Liflerin ortasındaki ince omurga.
    lif += yan_renk * (1.0 - smoothstep(0.0, 0.09, abs(f - 0.5))) * lif_gor * (0.07 + 0.25 * isik);
    renk = mix(renk, lif, o);

    // Sap: dipte kalın ve boynuz renginde, uca doğru incelen.
    let sk = mix(0.0135, 0.0012, smoothstep(0.0, 1.0, u)) * (0.12 + 0.88 * sqrt(clamp((u + 0.075) / 0.06, 0.0, 1.0)));
    let boyu = step(-0.075, u) * (1.0 - smoothstep(0.96, 1.0, u));
    let n = clamp((q.y - sy) / sk, -1.0, 1.0);
    let silindir = sqrt(max(1.0 - n * n, 0.0));
    let boynuz = 1.0 - smoothstep(0.02, 0.20, u);
    var sap = mix(vec3<f32>(0.075, 0.070, 0.115), vec3<f32>(0.34, 0.30, 0.30), boynuz) * (0.35 + 0.75 * silindir);
    sap += vec3<f32>(0.62, 0.64, 0.88) * pow(max(sqrt(max(1.0 - (n + 0.42) * (n + 0.42) * 2.2, 0.0)), 0.0), 9.0) * (0.22 + 0.5 * isik);
    sap += yan_renk * isik * 0.22 * silindir;
    let sap_o = (1.0 - smoothstep(sk - px, sk + px, abs(q.y - sy))) * boyu * step(-0.075, u);
    renk = mix(renk, sap, sap_o);

    // Köşe karartma.
    renk *= 1.0 - 0.45 * smoothstep(0.45, 1.15, length(ekr * vec2<f32>(0.75, 1.0)));
    // Açılışta karanlıktan gelsin.
    renk = mix(vec3<f32>(0.026, 0.028, 0.046), renk, smoothstep(0.0, 0.45, t));
    return vec4<f32>(renk, 1.0);
}
