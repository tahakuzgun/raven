//! Raven scene clips: the `file.newRavenScene` command, its undo step, and the media time a
//! trimmed, sped-up clip asks the source for.

use filmcraft_media::FrameRequest;
use filmcraft_render::{RenderOptions, render_sequence_rgba8};
use filmcraft_time::Tick;
use serde_json::json;

use crate::Session;
use crate::media_test_util::tmp_dir;

fn raven_project(dir: &std::path::Path) -> std::path::PathBuf {
    let yol = dir.join("sahne.raven.json");
    let json = r##"{
        "ad": "Deneme",
        "genislik": 64,
        "yukseklik": 36,
        "fps": 25.0,
        "arka": "#000000",
        "klasorler": [],
        "sahneler": [{
            "id": "s1",
            "ad": "sahne",
            "bas": 0.0,
            "sure": 6.0,
            "parlaklik": [{"t": 0.0, "d": 0.0}, {"t": 6.0, "d": 1.0}],
            "katmanlar": [{
                "id": "k1",
                "ad": "kutu",
                "icerik": {"tur": "duz", "renk": "#ffffff"}
            }]
        }]
    }"##;
    std::fs::write(&yol, json).unwrap();
    yol
}

fn fark(a: &[u8], b: &[u8]) -> i32 {
    a.iter().zip(b).map(|(x, y)| (*x as i32 - *y as i32).abs()).max().unwrap_or(0)
}

#[test]
fn raven_scene_command_ekler_ve_geri_alinir() {
    let dir = tmp_dir("raven-scene");
    let yol = raven_project(&dir);
    let mut s = Session::default();
    let r = s.execute("file.newRavenScene", json!({"path": yol.to_string_lossy()})).unwrap();
    let item = filmcraft_project::ItemId(r["item"].as_u64().unwrap());
    let m = s.project.item(item).and_then(|i| i.as_media()).unwrap();
    assert_eq!(m.info.video.as_ref().map(|v| (v.width, v.height, v.frame_rate.num, v.frame_rate.den)), Some((64, 36, 25, 1)));
    assert!((m.info.duration.seconds() - 6.0).abs() < 0.001);
    let spec = crate::commands::find("file.newRavenScene").unwrap();
    assert!(spec.params.contains("\"path\":str"));
    assert!((spec.enabled)(&s).is_ok());
    s.undo();
    assert!(s.project.item(item).is_none(), "undo takes the scene clip out");
    s.redo();
    assert!(s.project.item(item).is_some(), "redo puts it back");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn kirpma_ve_hiz_sonrasi_dogru_medya_zamani() {
    let dir = tmp_dir("raven-scene-time");
    let yol = raven_project(&dir);
    let mut s = Session::default();
    let item = s.execute("file.newRavenScene", json!({"path": yol.to_string_lossy()})).unwrap()["item"].as_u64().unwrap();
    let seq = s.execute("file.newSequence", json!({"name": "Seq", "width": 64, "height": 36, "fps": 25, "video": 1, "audio": 1})).unwrap()["sequence"]
        .as_u64()
        .unwrap();
    let placed = s
        .execute(
            "timeline.place",
            json!({"item": item, "track": "V1", "audioTrack": "A1", "time": 0, "sourceIn": {"seconds": 1.0}, "duration": {"seconds": 4.0}}),
        )
        .unwrap();
    let clip = placed["clips"][0].as_u64().unwrap();
    s.execute("clip.speedDuration", json!({"clips": [clip], "speed": 200, "ripple": false})).unwrap();
    let q = s.active_sequence().unwrap();
    let ti = q.find_item(filmcraft_project::ClipId(clip)).unwrap().1.clone();
    assert!((ti.speed - 2.0).abs() < 1e-9);
    let t = Tick::from_seconds_f64(0.5);
    let medya = ti.source_time_at(t);
    assert!((medya.seconds() - 2.0).abs() < 0.001, "kırpma 1 sn + 2x hız 0,5 sn = 2,0 sn (bulunan {})", medya.seconds());
    let provider = s.media.full_res_provider(s.project.clone(), s.services.clone());
    let (w, h, kare) = render_sequence_rgba8(&s.project, filmcraft_project::ItemId(seq), t, RenderOptions::default(), &provider);
    assert_eq!((w, h), (64, 36));
    let src = s.media.full_res_source(&s.project, filmcraft_project::ItemId(item), &*s.services).unwrap();
    let dogru = src.video_frame(FrameRequest::full(medya)).unwrap().to_rgba8();
    assert!(fark(&kare, &dogru) <= 3, "doğru medya zamanındaki kareyle en büyük fark {}", fark(&kare, &dogru));
    let yanlis = src.video_frame(FrameRequest::full(t)).unwrap().to_rgba8();
    assert!(fark(&kare, &yanlis) > 10, "yanlış medya zamanındaki kare ayırt edilmeli");
    let _ = std::fs::remove_dir_all(&dir);
}
