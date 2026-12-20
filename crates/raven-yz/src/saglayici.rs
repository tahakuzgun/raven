//! Sağlayıcılar (Claude, Codex, DeepSeek/OpenCode): kurulu CLI'yi bulma, sürümünü okuma,
//! komutun programını/argümanlarını kurma. Alt süreci başlatmak `oturum` işidir.

use raven_dil::t;
use anyhow::{Result, anyhow};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Saglayici {
    Claude,
    Codex,
    DeepSeek,
}

impl Saglayici {
    pub fn hepsi() -> [Saglayici; 3] {
        [Saglayici::Claude, Saglayici::Codex, Saglayici::DeepSeek]
    }

    pub fn ad(self) -> &'static str {
        match self {
            Saglayici::Claude => "Claude",
            Saglayici::Codex => "Codex",
            Saglayici::DeepSeek => "DeepSeek",
        }
    }

    pub fn anahtar(self) -> &'static str {
        match self {
            Saglayici::Claude => "claude",
            Saglayici::Codex => "codex",
            Saglayici::DeepSeek => "deepseek",
        }
    }

    pub fn coz(ad: &str) -> Option<Saglayici> {
        match ad.trim().to_lowercase().as_str() {
            "claude" => Some(Saglayici::Claude),
            "codex" | "chatgpt" => Some(Saglayici::Codex),
            "deepseek" | "opencode" => Some(Saglayici::DeepSeek),
            _ => None,
        }
    }

    pub fn varsayilan_model(self) -> &'static str {
        match self {
            Saglayici::Claude => "sonnet",
            Saglayici::Codex => "",
            Saglayici::DeepSeek => "opencode-go/deepseek-v4.1-flash",
        }
    }

    pub fn modeller(self) -> &'static [&'static str] {
        match self {
            Saglayici::Claude => &["sonnet", "opus", "haiku", "fable"],
            Saglayici::Codex => &[""],
            Saglayici::DeepSeek => &["opencode-go/deepseek-v4.1-flash"],
        }
    }

    /// Model adı boşsa sağlayıcının varsayılanı yazılır.
    pub fn model_yazi(self, model: &str) -> String {
        let m = model.trim();
        if m.is_empty() {
            t!("{} (default)", "{} (varsayılan)", self.ad())
        } else {
            m.to_string()
        }
    }
}

/// Alt sürecin programı ve programdan önce gelen sabit argümanları (ör. node + codex.js).
#[derive(Clone, Debug, PartialEq)]
pub struct KomutTemeli {
    pub program: PathBuf,
    pub on: Vec<String>,
    /// Kullanıcının PATH'te gördüğü dosya (bilgi için).
    pub yol: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct Kurulum {
    pub saglayici: Saglayici,
    pub kurulu: bool,
    pub surum: Option<String>,
    pub program: Option<PathBuf>,
}

pub fn pencresiz(k: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        k.creation_flags(CREATE_NO_WINDOW);
    }
    k
}

/// PATH'te dosyayı arar. Windows'ta uzantı da verilir (`claude.exe` gibi).
pub fn bul_path(ad: &str) -> Option<PathBuf> {
    let yol = std::env::var_os("PATH")?;
    std::env::split_paths(&yol).map(|d| d.join(ad)).find(|p| p.is_file())
}

fn npm_giris(rel: &str) -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    let p = PathBuf::from(appdata).join("npm").join("node_modules").join(rel);
    p.is_file().then_some(p)
}

fn cmd_ile(yol: &Path) -> KomutTemeli {
    KomutTemeli {
        program: PathBuf::from("cmd"),
        on: vec!["/C".to_string(), yol.display().to_string()],
        yol: Some(yol.to_path_buf()),
    }
}

/// Sağlayıcının komutunu çalıştırmanın temeli. Kurulu değilse hata.
pub fn komut_temeli(s: Saglayici) -> Result<KomutTemeli> {
    match s {
        Saglayici::Claude => {
            if let Some(p) = bul_path("claude.exe") {
                return Ok(KomutTemeli { program: p.clone(), on: Vec::new(), yol: Some(p) });
            }
            if let Some(p) = bul_path("claude.cmd") {
                return Ok(cmd_ile(&p));
            }
            Err(anyhow!(t!("claude.exe not found (not on PATH)", "claude.exe bulunamadı (PATH'te yok)")))
        }
        Saglayici::Codex => {
            // .cmd sarmalayıcısı tırnak sorunu çıkarır: doğrudan node ile JS giriş noktası.
            if let Some(js) = npm_giris("@openai/codex/bin/codex.js") {
                if let Some(node) = bul_path("node.exe").or_else(|| bul_path("node")) {
                    return Ok(KomutTemeli { program: node, on: vec![js.display().to_string()], yol: Some(js) });
                }
            }
            if let Some(p) = bul_path("codex.exe") {
                return Ok(KomutTemeli { program: p.clone(), on: Vec::new(), yol: Some(p) });
            }
            if let Some(p) = bul_path("codex.cmd") {
                return Ok(cmd_ile(&p));
            }
            Err(anyhow!(t!("codex not found (@openai/codex is not installed with npm and codex.exe is not on PATH)", "codex bulunamadı (npm ile kurulu @openai/codex yok ve PATH'te codex.exe yok)")))
        }
        Saglayici::DeepSeek => {
            if let Some(p) = npm_giris("opencode-ai/bin/opencode.exe") {
                return Ok(KomutTemeli { program: p.clone(), on: Vec::new(), yol: Some(p) });
            }
            if let Some(p) = bul_path("opencode.exe") {
                return Ok(KomutTemeli { program: p.clone(), on: Vec::new(), yol: Some(p) });
            }
            if let Some(p) = bul_path("opencode.cmd") {
                return Ok(cmd_ile(&p));
            }
            Err(anyhow!(t!("opencode not found (not on PATH)", "opencode bulunamadı (PATH'te yok)")))
        }
    }
}

/// Kurulu mu, sürümü ne? `--version` çalıştırır; yavaş olabilir, panel açılışında bir kez çağrılır.
pub fn kurulum(s: Saglayici) -> Kurulum {
    let Ok(t) = komut_temeli(s) else {
        return Kurulum { saglayici: s, kurulu: false, surum: None, program: None };
    };
    let mut c = Command::new(&t.program);
    c.args(&t.on).arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    pencresiz(&mut c);
    let surum = match c.output() {
        Ok(o) => {
            let metin = if o.stdout.iter().any(|b| !b.is_ascii_whitespace()) { String::from_utf8_lossy(&o.stdout) } else { String::from_utf8_lossy(&o.stderr) };
            let ilk = metin.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").to_string();
            if ilk.is_empty() { None } else { Some(ilk.chars().take(80).collect()) }
        }
        Err(_) => None,
    };
    Kurulum { saglayici: s, kurulu: true, surum, program: Some(t.program) }
}

pub fn hepsini_tespit_et() -> Vec<Kurulum> {
    Saglayici::hepsi().into_iter().map(kurulum).collect()
}

/// Sağlayıcının argümanları (programdan önceki sabitler `komut_temeli` içinde).
/// `sistem`: Claude için sistem mesajına eklenecek metin; Codex/DeepSeek'te kullanılmaz (çağıran mesaja ekler).
/// `mesaj`: Claude/Codex'te stdin'e yazılır, DeepSeek'te son argümandır.
pub fn argumanlar(s: Saglayici, model: &str, oturum: Option<&str>, klasor: &Path, sistem: &str, mesaj: &str) -> Vec<String> {
    let model = model.trim();
    match s {
        Saglayici::Claude => {
            let mut a = vec!["-p".into(), "--output-format".into(), "stream-json".into(), "--verbose".into()];
            if !model.is_empty() {
                a.extend(["--model".into(), model.to_string()]);
            }
            if !sistem.is_empty() {
                a.extend(["--append-system-prompt".into(), sistem.to_string()]);
            }
            if let Some(id) = oturum.filter(|x| !x.is_empty()) {
                a.extend(["--resume".into(), id.to_string()]);
            }
            a
        }
        Saglayici::Codex => {
            let mut a: Vec<String> = vec!["exec".into()];
            if let Some(id) = oturum.filter(|x| !x.is_empty()) {
                a.extend(["resume".into(), id.to_string()]);
            }
            a.extend(["--json".into(), "--skip-git-repo-check".into()]);
            if !model.is_empty() {
                a.extend(["--model".into(), model.to_string()]);
            }
            if oturum.is_none() {
                a.extend(["-C".into(), klasor.display().to_string()]);
            }
            a.push("-".into());
            a
        }
        Saglayici::DeepSeek => {
            let m = if model.is_empty() { s.varsayilan_model() } else { model };
            let mut a: Vec<String> = vec![
                "run".into(),
                "-m".into(),
                m.to_string(),
                "--variant".into(),
                "high".into(),
                "--format".into(),
                "json".into(),
            ];
            if let Some(id) = oturum.filter(|x| !x.is_empty()) {
                a.extend(["-s".into(), id.to_string()]);
            }
            a.push(mesaj.to_string());
            a
        }
    }
}

/// İstem stdin'den mi gidecek? (Claude ve Codex evet, DeepSeek son argüman.)
pub fn stdin_ile(s: Saglayici) -> bool {
    matches!(s, Saglayici::Claude | Saglayici::Codex)
}

/// Komutu deneme için kurar (testlerde argümanları görmek için de kullanılır).
#[allow(dead_code)]
pub fn komut_deneme(s: Saglayici, args: &[String]) -> Result<Command> {
    let t = komut_temeli(s)?;
    let mut c = Command::new(&t.program);
    c.args(&t.on).args(args);
    Ok(c)
}

#[allow(dead_code)]
pub fn aciklama(s: Saglayici) -> String {
    let k = kurulum(s);
    if !k.kurulu {
        t!("{}: not installed", "{}: kurulu değil", s.ad())
    } else {
        format!("{}: {}", s.ad(), k.surum.unwrap_or_else(|| t!("version unknown", "sürüm bilinmiyor").into()))
    }
}

