//! Her ffmpeg efektinin gerçekten ses döndürdüğünü doğrular.
use raven_sesed::editor::{EfektAyar, Suzgec};

#[test]
fn butun_efektler_ses_dondurur() {
    let hz = raven_sesed::HIZ as usize;
    // 1 sn 440 Hz, ortasında 0,8 sn sessizlik olan 2,8 sn stereo ses.
    let mut o = Vec::new();
    for i in 0..(hz * 28 / 10) {
        let t = i as f32 / hz as f32;
        let v = if (1.0..1.8).contains(&t) { 0.0 } else { (t * 440.0 * std::f32::consts::TAU).sin() * 0.5 };
        o.push(v);
        o.push(v);
    }
    let e = EfektAyar { perde_yarim: 3.0, ..Default::default() };
    for s in Suzgec::hepsi() {
        let af = e.af(s);
        let c = raven_sesed::ffmpeg::suzgec(&o, &af).unwrap_or_else(|h| panic!("{}: {h:#}", s.ad()));
        assert!(!c.is_empty() && c.iter().all(|x| x.is_finite()), "{} bozuk", s.ad());
        let sn = c.len() as f32 / 2.0 / hz as f32;
        eprintln!("{:<24} {:>5.2} sn  ({af})", s.ad(), sn);
        if s == Suzgec::SessizlikSil {
            assert!(sn < 2.5, "sessizlik silinmedi: {sn}");
        }
    }
}
