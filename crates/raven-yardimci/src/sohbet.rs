//! Program içindeki sohbet: Claude (claude.exe) ya da ChatGPT (codex) alt süreç olarak çalışır, Raven'ın
//! MCP araçlarıyla projeyi canlı değiştirir. Taha'nın kendi aboneliği kullanılır, anahtar istenmez.

use anyhow::{Result, anyhow};
use raven_model::oturum::veri_klasoru;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};

/// Alt süreç için konsol penceresi açılmaz.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Yapay {
    Claude,
    ChatGpt,
}

#[derive(Clone, Debug)]
pub struct Istek {
    pub yapay: Yapay,
    pub mesaj: String,
    /// Önceki turun oturum kimliği (sohbet sürsün).
    pub oturum: Option<String>,
    /// CLAUDE.md ve beceriler buradan okunur (Kanallar klasörü).
    pub calisma_dizini: PathBuf,
    /// MCP sunucusu olarak çalıştırılacak program (`raven.exe mcp`).
    pub raven_exe: PathBuf,
    pub ek_talimat: String,
}

#[derive(Clone, Debug)]
pub enum Olay {
    /// Yanıttan bir metin parçası (ekrana eklenir).
    Yazi(String),
    /// Kullanılan araç, kısa açıklama ("kare alındı 12.5 sn").
    Arac(String),
    Oturum(String),
    Bitti,
    Hata(String),
}

pub struct Sohbet {
    pub olaylar: Receiver<Olay>,
    pid: u32,
    /// Alt süreç çıktı ve bitti (öldürmeye gerek yok).
    bitti: Arc<AtomicBool>,
    /// Kullanıcı iptal etti: kapanış hatası gösterilmez.
    iptal_edildi: Arc<AtomicBool>,
}

impl Sohbet {
    /// Alt süreci ve ağacını öldürür.
    pub fn iptal(&mut self) {
        self.iptal_edildi.store(true, Ordering::SeqCst);
        if !self.bitti.load(Ordering::SeqCst) {
            let _ = Command::new("taskkill")
                .args(["/T", "/F", "/PID", &self.pid.to_string()])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
}

impl Drop for Sohbet {
    fn drop(&mut self) {
        self.iptal();
    }
}

pub fn gonder(istek: Istek) -> Result<Sohbet> {
    let (program, args, metin) = komut_hazirla(&istek)?;
    let mut child = Command::new(&program)
        .args(&args)
        .current_dir(&istek.calisma_dizini)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| anyhow!("{} başlatılamadı: {e}", program.display()))?;
    let pid = child.id();
    if let Some(mut girdi) = child.stdin.take() {
        // İstem ayrı iş parçacığında yazılır: alt süreç çıktı üretirken takılmasın.
        std::thread::spawn(move || {
            let _ = girdi.write_all(metin.as_bytes());
        });
    }
    let (Some(cikti), Some(mut hata)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        return Err(anyhow!("alt süreç boruları açılamadı"));
    };
    let (tx, rx) = channel();
    let bitti = Arc::new(AtomicBool::new(false));
    let iptal_edildi = Arc::new(AtomicBool::new(false));
    let (bitti_t, iptal_t) = (bitti.clone(), iptal_edildi.clone());
    let yapay = istek.yapay;
    let ad = if yapay == Yapay::Claude { "Claude" } else { "ChatGPT" };
    std::thread::spawn(move || {
        let hata_okuyucu = std::thread::spawn(move || {
            let mut s = String::new();
            let _ = hata.read_to_string(&mut s);
            s
        });
        let mut ayristirici = Ayristirici::new(yapay);
        for satir in BufReader::new(cikti).lines().map_while(std::result::Result::ok) {
            for olay in ayristirici.satir(&satir) {
                let _ = tx.send(olay);
            }
        }
        let durum = child.wait();
        let stderr = hata_okuyucu.join().unwrap_or_default();
        bitti_t.store(true, Ordering::SeqCst);
        let basarisiz = !durum.map(|d| d.success()).unwrap_or(false);
        if basarisiz && !ayristirici.hata_var && !iptal_t.load(Ordering::SeqCst) {
            let _ = tx.send(Olay::Hata(format!("{ad} hata ile kapandı{}", son_satirlar(&stderr))));
        }
        let _ = tx.send(Olay::Bitti);
    });
    Ok(Sohbet { olaylar: rx, pid, bitti, iptal_edildi })
}

/// (çalıştırılacak program, argümanlar, stdin'e yazılacak istem)
fn komut_hazirla(istek: &Istek) -> Result<(PathBuf, Vec<String>, String)> {
    let raven = istek.raven_exe.display().to_string();
    match istek.yapay {
        Yapay::Claude => {
            let exe = bul_path("claude.exe").ok_or_else(|| anyhow!("claude.exe bulunamadı (PATH'te yok)"))?;
            // MCP ayarı dosyada: yol boşluk ya da tırnak içerse bile komut satırı bozulmaz.
            let cfg = veri_klasoru().join("mcp-claude.json");
            std::fs::write(&cfg, json!({"mcpServers": {"raven": {"command": raven, "args": ["mcp"]}}}).to_string())?;
            let mut a: Vec<String> = vec![
                "-p".into(),
                "--output-format".into(),
                "stream-json".into(),
                "--verbose".into(),
                "--include-partial-messages".into(),
                "--mcp-config".into(),
                cfg.display().to_string(),
                "--strict-mcp-config".into(),
                "--allowedTools".into(),
                "mcp__raven,Read,Glob,Grep,Skill".into(),
            ];
            // Sınama için model seçimi (boşsa CLI'nin varsayılanı).
            if let Ok(m) = std::env::var("RAVEN_CLAUDE_MODEL")
                && !m.is_empty()
            {
                a.extend(["--model".to_string(), m]);
            }
            if !istek.ek_talimat.is_empty() {
                a.extend(["--append-system-prompt".to_string(), istek.ek_talimat.clone()]);
            }
            if let Some(o) = &istek.oturum {
                a.extend(["--resume".to_string(), o.clone()]);
            }
            Ok((exe, a, istek.mesaj.clone()))
        }
        Yapay::ChatGpt => {
            // .cmd sarmalayıcısı tırnak sorunu çıkarır: doğrudan node ile JS giriş noktası.
            let js = std::env::var_os("APPDATA")
                .map(|d| PathBuf::from(d).join("npm/node_modules/@openai/codex/bin/codex.js"))
                .filter(|p| p.is_file())
                .ok_or_else(|| anyhow!("codex bulunamadı (npm ile kurulu @openai/codex yok)"))?;
            let mut a = vec![js.display().to_string(), "exec".to_string()];
            if let Some(o) = &istek.oturum {
                a.extend(["resume".to_string(), o.clone()]);
            }
            a.extend(["--json".to_string(), "--skip-git-repo-check".to_string()]);
            if istek.oturum.is_none() {
                a.extend(["-C".to_string(), istek.calisma_dizini.display().to_string()]);
            }
            a.extend([
                "-c".to_string(),
                format!("mcp_servers.raven.command='{raven}'"),
                "-c".to_string(),
                "mcp_servers.raven.args=['mcp']".to_string(),
                // Raven'ın araçları arka planda çalışır: onay istemi olmadan (yoksa exec modunda reddedilir).
                "-c".to_string(),
                "mcp_servers.raven.default_tools_approval_mode=\"approve\"".to_string(),
                "-".to_string(),
            ]);
            // Codex'te sistem talimatı ayrı bayrak değil: istemin başına eklenir.
            let metin = if istek.ek_talimat.is_empty() { istek.mesaj.clone() } else { format!("{}\n\n{}", istek.ek_talimat, istek.mesaj) };
            Ok((PathBuf::from("node"), a, metin))
        }
    }
}

fn bul_path(ad: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(ad)).find(|p| p.is_file())
}

fn son_satirlar(s: &str) -> String {
    let satirlar: Vec<&str> = s.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if satirlar.is_empty() {
        return String::new();
    }
    let son = satirlar[satirlar.len().saturating_sub(3)..].join(" | ");
    let kirpilmis: String = son.chars().skip(son.chars().count().saturating_sub(300)).collect();
    format!(": {kirpilmis}")
}

/// Araç adı ve girdisinden kısa Türkçe olmayan ama okunur açıklama ("raven_kare {\"t\":12.5}").
fn arac_aciklamasi(ad: &str, girdi: &Value) -> String {
    let kisa = ad.strip_prefix("mcp__raven__").unwrap_or(ad);
    let bos = girdi.is_null() || girdi.as_object().is_some_and(|m| m.is_empty());
    if bos {
        return kisa.to_string();
    }
    let g: String = girdi.to_string().chars().take(120).collect();
    format!("{kisa} {g}")
}

/// Alt sürecin çıktı satırlarını olaylara çevirir. Claude stream-json, Codex JSONL biçimini okur.
struct Ayristirici {
    yapay: Yapay,
    son_oturum: Option<String>,
    /// Claude: metin parçaları akıyorsa tam metin tekrar yazılmaz.
    akis_yazi: bool,
    gorulen_arac: Vec<String>,
    /// Codex: iki iletinin arasına boşluk konur.
    yazi_var: bool,
    hata_var: bool,
}

impl Ayristirici {
    fn new(yapay: Yapay) -> Self {
        Ayristirici { yapay, son_oturum: None, akis_yazi: false, gorulen_arac: Vec::new(), yazi_var: false, hata_var: false }
    }

    fn satir(&mut self, satir: &str) -> Vec<Olay> {
        let Ok(v) = serde_json::from_str::<Value>(satir) else { return Vec::new() };
        let mut o = Vec::new();
        match self.yapay {
            Yapay::Claude => self.claude(&v, &mut o),
            Yapay::ChatGpt => self.codex(&v, &mut o),
        }
        o
    }

    fn oturum(&mut self, sid: &str, o: &mut Vec<Olay>) {
        if self.son_oturum.as_deref() != Some(sid) {
            self.son_oturum = Some(sid.to_string());
            o.push(Olay::Oturum(sid.to_string()));
        }
    }

    fn claude(&mut self, v: &Value, o: &mut Vec<Olay>) {
        if let Some(sid) = v.get("session_id").and_then(Value::as_str) {
            self.oturum(sid, o);
        }
        match v["type"].as_str() {
            Some("stream_event") => {
                let d = &v["event"]["delta"];
                if d["type"] == "text_delta"
                    && let Some(t) = d["text"].as_str()
                {
                    self.akis_yazi = true;
                    o.push(Olay::Yazi(t.to_string()));
                }
            }
            Some("assistant") => {
                for blok in v["message"]["content"].as_array().into_iter().flatten() {
                    match blok["type"].as_str() {
                        Some("text") if !self.akis_yazi => {
                            if let Some(t) = blok["text"].as_str() {
                                o.push(Olay::Yazi(t.to_string()));
                            }
                        }
                        Some("tool_use") => {
                            // Aynı araç çağrısı birden çok kez gelebilir: kimliğine bakılır.
                            let id = blok["id"].as_str().unwrap_or("").to_string();
                            if !id.is_empty() && self.gorulen_arac.contains(&id) {
                                continue;
                            }
                            self.gorulen_arac.push(id);
                            o.push(Olay::Arac(arac_aciklamasi(blok["name"].as_str().unwrap_or(""), &blok["input"])));
                        }
                        _ => {}
                    }
                }
            }
            Some("result") if v["is_error"].as_bool() == Some(true) => {
                self.hata_var = true;
                let mesaj = v["result"].as_str().or(v["subtype"].as_str()).unwrap_or("bilinmeyen hata");
                o.push(Olay::Hata(mesaj.to_string()));
            }
            _ => {}
        }
    }

    fn codex(&mut self, v: &Value, o: &mut Vec<Olay>) {
        match v["type"].as_str() {
            Some("thread.started") => {
                if let Some(id) = v["thread_id"].as_str() {
                    self.oturum(id, o);
                }
            }
            Some("item.started") if v["item"]["type"] == "mcp_tool_call" => {
                let it = &v["item"];
                o.push(Olay::Arac(arac_aciklamasi(it["tool"].as_str().unwrap_or(""), &it["arguments"])));
            }
            Some("item.completed") if v["item"]["type"] == "agent_message" => {
                if let Some(t) = v["item"]["text"].as_str() {
                    if self.yazi_var {
                        o.push(Olay::Yazi("\n\n".into()));
                    }
                    self.yazi_var = true;
                    o.push(Olay::Yazi(t.to_string()));
                }
            }
            Some("turn.failed" | "error") => {
                self.hata_var = true;
                let mesaj = v["error"]["message"].as_str().or(v["message"].as_str()).unwrap_or("bilinmeyen hata");
                o.push(Olay::Hata(mesaj.to_string()));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;

    fn olaylar(a: &mut Ayristirici, satirlar: &[&str]) -> Vec<Olay> {
        satirlar.iter().flat_map(|s| a.satir(s)).collect()
    }

    #[test]
    fn claude_metin_bir_kez_yazilir() {
        let mut a = Ayristirici::new(Yapay::Claude);
        let o = olaylar(
            &mut a,
            &[
                r#"{"type":"system","subtype":"init","session_id":"s1"}"#,
                r#"{"type":"stream_event","session_id":"s1","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Mer"}}}"#,
                r#"{"type":"stream_event","session_id":"s1","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"haba"}}}"#,
                r#"{"type":"assistant","session_id":"s1","message":{"content":[{"type":"text","text":"Merhaba"}]}}"#,
                r#"{"type":"result","is_error":false,"result":"Merhaba","session_id":"s1"}"#,
            ],
        );
        let metin: String = o.iter().filter_map(|x| if let Olay::Yazi(t) = x { Some(t.as_str()) } else { None }).collect();
        assert_eq!(metin, "Merhaba");
        assert_eq!(o.iter().filter(|x| matches!(x, Olay::Oturum(s) if s == "s1")).count(), 1);
    }

    #[test]
    fn claude_arac_cagrisi_ve_hata() {
        let mut a = Ayristirici::new(Yapay::Claude);
        let satir = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"mcp__raven__raven_kare","input":{"t":12.5}}]}}"#;
        let o = olaylar(&mut a, &[satir, satir, r#"{"type":"result","is_error":true,"result":"Açık proje yok"}"#]);
        assert!(matches!(&o[0], Olay::Arac(s) if s.starts_with("raven_kare {")));
        assert_eq!(o.iter().filter(|x| matches!(x, Olay::Arac(_))).count(), 1);
        assert!(matches!(o.last(), Some(Olay::Hata(s)) if s == "Açık proje yok"));
        assert!(a.hata_var);
    }

    #[test]
    fn codex_olaylari() {
        let mut a = Ayristirici::new(Yapay::ChatGpt);
        let o = olaylar(
            &mut a,
            &[
                r#"{"type":"thread.started","thread_id":"th-1"}"#,
                r#"{"type":"item.started","item":{"id":"i1","type":"mcp_tool_call","server":"raven","tool":"raven_projeler","arguments":{}}}"#,
                r#"{"type":"item.completed","item":{"id":"i2","type":"agent_message","text":"Deneme"}}"#,
                r#"{"type":"item.completed","item":{"id":"i3","type":"agent_message","text":"Bitti"}}"#,
                r#"{"type":"turn.failed","error":{"message":"kota doldu"}}"#,
            ],
        );
        assert!(matches!(&o[0], Olay::Oturum(s) if s == "th-1"));
        assert!(matches!(&o[1], Olay::Arac(s) if s == "raven_projeler"));
        assert!(matches!(&o[2], Olay::Yazi(s) if s == "Deneme"));
        assert!(matches!(&o[4], Olay::Yazi(s) if s == "Bitti"));
        assert!(matches!(o.last(), Some(Olay::Hata(s)) if s == "kota doldu"));
    }

    #[test]
    fn bozuk_satir_yok_sayilir() {
        let mut a = Ayristirici::new(Yapay::ChatGpt);
        assert!(a.satir("Reconnecting...").is_empty());
    }
}
