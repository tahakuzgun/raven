//! Sağlayıcı akış ayrıştırıcıları. Her satır bir JSON olayıdır; bozuk ya da JSON olmayan
//! satırlar yok sayılır. Claude `stream-json`, Codex `exec --json`, OpenCode `--format json` biçimleri.

use raven_dil::{t, tf};
use crate::olay::{AracCagrisi, AracSonucu, Bitis, Olay};
use crate::saglayici::Saglayici;
use serde_json::Value;
use std::collections::HashMap;

/// Tek satıra sıkıştırır ve `en` karaktere kısaltır.
pub fn kisalt(s: &str, en: usize) -> String {
    let tek: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let n = tek.chars().count();
    if n <= en {
        return tek;
    }
    let bas: String = tek.chars().take(en.saturating_sub(1)).collect();
    format!("{bas}…")
}

/// JSON değerinden okunur metin çıkarır (dizileri satır satır birleştirir, nesnede text/content/output arar).
pub fn deger_metin(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Bool(_) | Value::Number(_) => v.to_string(),
        Value::Array(a) => a.iter().map(deger_metin).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n"),
        Value::Object(m) => {
            for k in ["text", "message", "content", "output", "result"] {
                if let Some(x) = m.get(k)
                    && !x.is_null()
                {
                    let s = deger_metin(x);
                    if !s.is_empty() {
                        return s;
                    }
                }
            }
            v.to_string()
        }
    }
}

/// Araç girdisinden kısa özet: bilinen alanlar (komut, yol, sorgu...) varsa onlar, yoksa JSON.
pub fn arac_ozeti(girdi: &Value) -> String {
    if girdi.is_null() {
        return String::new();
    }
    if let Some(obj) = girdi.as_object() {
        if obj.is_empty() {
            return String::new();
        }
        for k in ["command", "cmd", "title", "description", "path", "file_path", "pattern", "query"] {
            if let Some(s) = obj.get(k).and_then(Value::as_str)
                && !s.trim().is_empty()
            {
                return kisalt(s, 140);
            }
        }
    }
    let g = girdi.to_string();
    kisalt(&g, 140)
}

fn u64_al(v: &Value, ad: &str) -> Option<u64> {
    v.get(ad).and_then(Value::as_u64)
}

struct Ayristirici {
    saglayici: Saglayici,
    son_oturum: Option<String>,
    akis_yazi: bool,
    gorulen_arac: Vec<String>,
    arac_adlari: HashMap<String, String>,
    yazi_var: bool,
    hata_var: bool,
    bitti: bool,
    toplam_maliyet: Option<f64>,
    toplam_giris: Option<u64>,
    toplam_cikis: Option<u64>,
    toplam_token: Option<u64>,
    sure_ms: Option<u64>,
    ilk_zaman: Option<u64>,
    son_zaman: Option<u64>,
    son_metin_id: Option<String>,
}

impl Ayristirici {
    pub fn yeni(saglayici: Saglayici) -> Self {
        Ayristirici {
            saglayici,
            son_oturum: None,
            akis_yazi: false,
            gorulen_arac: Vec::new(),
            arac_adlari: HashMap::new(),
            yazi_var: false,
            hata_var: false,
            bitti: false,
            toplam_maliyet: None,
            toplam_giris: None,
            toplam_cikis: None,
            toplam_token: None,
            sure_ms: None,
            ilk_zaman: None,
            son_zaman: None,
            son_metin_id: None,
        }
    }

    pub fn hata_var(&self) -> bool {
        self.hata_var
    }

    pub fn bitti(&self) -> bool {
        self.bitti
    }

    fn maliyet_ekle(&mut self, x: Option<f64>) {
        if let Some(v) = x {
            self.toplam_maliyet = Some(self.toplam_maliyet.unwrap_or(0.0) + v);
        }
    }

    fn giris_ekle(&mut self, x: Option<u64>) {
        if let Some(v) = x {
            self.toplam_giris = Some(self.toplam_giris.unwrap_or(0).saturating_add(v));
        }
    }

    fn cikis_ekle(&mut self, x: Option<u64>) {
        if let Some(v) = x {
            self.toplam_cikis = Some(self.toplam_cikis.unwrap_or(0).saturating_add(v));
        }
    }

    fn toplam_ekle(&mut self, x: Option<u64>) {
        if let Some(v) = x {
            self.toplam_token = Some(self.toplam_token.unwrap_or(0).saturating_add(v));
        }
    }

    fn bitis_olustur(&self, basarili: bool, iptal: bool) -> Bitis {
        let sure = self.sure_ms.or_else(|| match (self.ilk_zaman, self.son_zaman) {
            (Some(a), Some(b)) if b >= a => Some(b - a),
            _ => None,
        });
        let toplam = self.toplam_token.or_else(|| match (self.toplam_giris, self.toplam_cikis) {
            (Some(g), Some(c)) => Some(g.saturating_add(c)),
            (Some(g), None) => Some(g),
            (None, Some(c)) => Some(c),
            _ => None,
        });
        Bitis {
            basarili,
            iptal,
            maliyet: self.toplam_maliyet,
            giris_token: self.toplam_giris,
            cikis_token: self.toplam_cikis,
            toplam_token: toplam,
            sure_ms: sure,
        }
    }

    fn hata_yaz(&mut self, mesaj: String, o: &mut Vec<Olay>) {
        self.hata_var = true;
        o.push(Olay::Hata(mesaj));
    }

    fn oturum(&mut self, sid: &str, o: &mut Vec<Olay>) {
        if sid.is_empty() {
            return;
        }
        if self.son_oturum.as_deref() != Some(sid) {
            self.son_oturum = Some(sid.to_string());
            o.push(Olay::Oturum(sid.to_string()));
        }
    }

    fn arac_basladi(&mut self, kimlik: &str, ad: String, ozet: String, o: &mut Vec<Olay>) -> bool {
        let anahtar = if kimlik.is_empty() { format!("{ad}:{ozet}") } else { kimlik.to_string() };
        if self.gorulen_arac.contains(&anahtar) {
            return false;
        }
        self.gorulen_arac.push(anahtar.clone());
        self.arac_adlari.insert(anahtar.clone(), ad.clone());
        self.yazi_var = false;
        self.son_metin_id = None;
        let kimlik_s = if kimlik.is_empty() { None } else { Some(kimlik.to_string()) };
        if !kimlik.is_empty() {
            self.arac_adlari.insert(kimlik.to_string(), ad.clone());
        }
        o.push(Olay::Arac(AracCagrisi { kimlik: kimlik_s, ad, ozet }));
        true
    }

    fn arac_sonucu(&mut self, kimlik: Option<&str>, ad: Option<String>, metin: String, hata: bool, o: &mut Vec<Olay>) {
        self.yazi_var = false;
        self.son_metin_id = None;
        let ad = ad.or_else(|| kimlik.and_then(|k| self.arac_adlari.get(k).cloned()));
        o.push(Olay::AracSonuc(AracSonucu { kimlik: kimlik.map(str::to_string), ad, sonuc: kisalt(&metin, 240), hata }));
    }

    /// Bir stdout satırını işler.
    pub fn satir(&mut self, satir: &str) -> Vec<Olay> {
        let Ok(v) = serde_json::from_str::<Value>(satir) else { return Vec::new() };
        if let Some(ts) = v.get("timestamp").and_then(Value::as_u64) {
            if self.ilk_zaman.is_none() {
                self.ilk_zaman = Some(ts);
            }
            self.son_zaman = Some(ts);
        }
        if let Some(sid) = v.get("session_id").and_then(Value::as_str) {
            // Claude: her olayda session_id olabilir.
            let mut o = Vec::new();
            self.oturum(sid, &mut o);
            if self.saglayici == Saglayici::Claude {
                self.claude(&v, &mut o);
            }
            return o;
        }
        if let Some(sid) = v.get("sessionID").and_then(Value::as_str)
            && self.saglayici == Saglayici::DeepSeek
        {
            let mut o = Vec::new();
            self.oturum(sid, &mut o);
            self.opencode(&v, &mut o);
            return o;
        }
        let mut o = Vec::new();
        match self.saglayici {
            Saglayici::Claude => self.claude(&v, &mut o),
            Saglayici::Codex => self.codex(&v, &mut o),
            Saglayici::DeepSeek => self.opencode(&v, &mut o),
        }
        o
    }

    /// Akış bittiğinde: ayrıştırıcı bir bitiş olayı yazmadıysa onu üretir.
    pub fn kapanis(&mut self, cikis_basarili: bool, iptal: bool) -> Vec<Olay> {
        if self.bitti {
            return Vec::new();
        }
        self.bitti = true;
        let basarili = cikis_basarili && !iptal && !self.hata_var;
        vec![Olay::Bitis(self.bitis_olustur(basarili, iptal))]
    }

    fn claude(&mut self, v: &Value, o: &mut Vec<Olay>) {
        match v["type"].as_str() {
            Some("stream_event") => {
                let ev = &v["event"];
                if ev["type"] == "message_start" {
                    self.akis_yazi = false;
                }
                let d = &ev["delta"];
                if d["type"] == "text_delta"
                    && let Some(t) = d["text"].as_str()
                {
                    self.akis_yazi = true;
                    o.push(Olay::Metin(t.to_string()));
                }
            }
            Some("assistant") => {
                for blok in v["message"]["content"].as_array().into_iter().flatten() {
                    match blok["type"].as_str() {
                        Some("text") => {
                            if !self.akis_yazi
                                && let Some(t) = blok["text"].as_str()
                                && !t.is_empty()
                            {
                                o.push(Olay::Metin(t.to_string()));
                            }
                        }
                        Some("tool_use") => {
                            let id = blok["id"].as_str().unwrap_or("");
                            let ad = blok["name"].as_str().unwrap_or(t!("tool", "araç")).to_string();
                            let ozet = arac_ozeti(&blok["input"]);
                            self.arac_basladi(id, ad, ozet, o);
                        }
                        Some("tool_result") => {
                            self.claude_tool_result(blok, o);
                        }
                        _ => {}
                    }
                }
            }
            Some("user") => {
                for blok in v["message"]["content"].as_array().into_iter().flatten() {
                    if blok["type"] == "tool_result" {
                        self.claude_tool_result(blok, o);
                    }
                }
            }
            Some("result") => {
                let is_error = v["is_error"].as_bool().unwrap_or(false);
                let subtype = v["subtype"].as_str();
                let usage = &v["usage"];
                let input = u64_al(usage, "input_tokens").unwrap_or(0);
                let cache_yaz = u64_al(usage, "cache_creation_input_tokens").unwrap_or(0);
                let cache_oku = u64_al(usage, "cache_read_input_tokens").unwrap_or(0);
                let cikis = u64_al(usage, "output_tokens");
                self.giris_ekle(Some(input.saturating_add(cache_yaz).saturating_add(cache_oku)));
                self.cikis_ekle(cikis);
                self.maliyet_ekle(v["total_cost_usd"].as_f64());
                if let Some(ms) = v["duration_ms"].as_u64() {
                    self.sure_ms = Some(ms);
                }
                let basarili = !is_error && matches!(subtype, Some("success") | None);
                if !basarili {
                    let mesaj = v["result"]
                        .as_str()
                        .filter(|s| !s.trim().is_empty())
                        .or(subtype)
                        .unwrap_or("Claude hata verdi")
                        .to_string();
                    self.hata_yaz(mesaj, o);
                }
                o.push(Olay::Bitis(self.bitis_olustur(basarili, false)));
                self.bitti = true;
            }
            _ => {}
        }
    }

    fn claude_tool_result(&mut self, blok: &Value, o: &mut Vec<Olay>) {
        let id = blok["tool_use_id"].as_str().unwrap_or("");
        let hata = blok["is_error"].as_bool().unwrap_or(false);
        let metin = blok.get("content").map(deger_metin).unwrap_or_default();
        self.arac_sonucu(if id.is_empty() { None } else { Some(id) }, None, metin, hata, o);
    }

    fn codex(&mut self, v: &Value, o: &mut Vec<Olay>) {
        match v["type"].as_str() {
            Some("thread.started") => {
                if let Some(id) = v["thread_id"].as_str() {
                    self.oturum(id, o);
                }
            }
            Some("item.started") => {
                let it = &v["item"];
                self.codex_arac_baslat(it, o);
            }
            Some("item.completed") => {
                let it = &v["item"];
                match it["type"].as_str() {
                    Some("agent_message") => {
                        if let Some(t) = it["text"].as_str()
                            && !t.is_empty()
                        {
                            if self.yazi_var {
                                o.push(Olay::Metin("\n\n".into()));
                            }
                            self.yazi_var = true;
                            o.push(Olay::Metin(t.to_string()));
                        }
                    }
                    Some("command_execution") => {
                        self.codex_arac_baslat(it, o);
                        let id = it["id"].as_str();
                        let cikis = it["exit_code"].as_i64();
                        let durum = it["status"].as_str();
                        let mut metin = it.get("aggregated_output").or_else(|| it.get("output")).map(deger_metin).unwrap_or_default();
                        if metin.trim().is_empty() {
                            if let Some(c) = cikis {
                                metin = tf!("exit code {c}", "çıkış kodu {c}");
                            }
                        }
                        let hata = cikis.is_some_and(|c| c != 0) || matches!(durum, Some("failed" | "error"));
                        self.arac_sonucu(id, Some("komut".into()), metin, hata, o);
                    }
                    Some("mcp_tool_call") => {
                        self.codex_arac_baslat(it, o);
                        let id = it["id"].as_str();
                        let ad = it["tool"].as_str().or_else(|| it["name"].as_str()).unwrap_or(t!("tool", "araç")).to_string();
                        let hata = !it["error"].is_null() && it["error"].as_str() != Some("");
                        let metin = if hata {
                            deger_metin(&it["error"])
                        } else {
                            it.get("result").map(deger_metin).unwrap_or_default()
                        };
                        self.arac_sonucu(id, Some(ad), metin, hata, o);
                    }
                    Some("file_change") => {
                        self.codex_arac_baslat(it, o);
                        let id = it["id"].as_str();
                        let hata = it["status"].as_str() == Some("failed");
                        let metin = it
                            .get("changes")
                            .or_else(|| it.get("result"))
                            .map(deger_metin)
                            .unwrap_or_default();
                        self.arac_sonucu(id, Some("dosya".into()), metin, hata, o);
                    }
                    Some("web_search") => {
                        self.codex_arac_baslat(it, o);
                        let id = it["id"].as_str();
                        let metin = it.get("result").or_else(|| it.get("output")).map(deger_metin).unwrap_or_default();
                        self.arac_sonucu(id, Some("arama".into()), metin, false, o);
                    }
                    _ => {}
                }
            }
            Some("turn.completed") => {
                let u = &v["usage"];
                let giris = u64_al(u, "input_tokens");
                let cikis = u64_al(u, "output_tokens");
                let akil = u64_al(u, "reasoning_output_tokens").unwrap_or(0);
                self.giris_ekle(giris);
                self.cikis_ekle(cikis.map(|c| c.saturating_add(akil)));
                if let (Some(g), Some(c)) = (self.toplam_giris, self.toplam_cikis) {
                    self.toplam_ekle(Some(g.saturating_add(c)));
                    self.toplam_token = Some(g.saturating_add(c));
                }
                let basarili = !self.hata_var;
                o.push(Olay::Bitis(self.bitis_olustur(basarili, false)));
                self.bitti = true;
            }
            Some("turn.failed") => {
                let mesaj = v["error"]["message"].as_str().or(v["message"].as_str()).unwrap_or("Codex hata verdi").to_string();
                self.hata_yaz(mesaj, o);
                o.push(Olay::Bitis(self.bitis_olustur(false, false)));
                self.bitti = true;
            }
            Some("error") => {
                let mesaj = v["error"]["message"].as_str().or(v["message"].as_str()).unwrap_or(t!("Codex error", "Codex hatası")).to_string();
                self.hata_yaz(mesaj, o);
            }
            _ => {}
        }
    }

    fn codex_arac_baslat(&mut self, it: &Value, o: &mut Vec<Olay>) {
        let id = it["id"].as_str().unwrap_or("");
        let (ad, ozet) = match it["type"].as_str() {
            Some("command_execution") => ("komut".to_string(), arac_ozeti(it.get("command").unwrap_or(&Value::Null))),
            Some("mcp_tool_call") => {
                let ad = it["tool"].as_str().or_else(|| it["name"].as_str()).unwrap_or(t!("tool", "araç")).to_string();
                (ad, arac_ozeti(it.get("arguments").unwrap_or(&Value::Null)))
            }
            Some("file_change") => ("dosya".to_string(), arac_ozeti(it.get("changes").unwrap_or(&Value::Null))),
            Some("web_search") => ("arama".to_string(), arac_ozeti(it.get("query").unwrap_or(&Value::Null))),
            _ => return,
        };
        self.arac_basladi(id, ad, ozet, o);
    }

    fn opencode(&mut self, v: &Value, o: &mut Vec<Olay>) {
        let part = &v["part"];
        match v["type"].as_str() {
            Some("text") => {
                if let Some(t) = part["text"].as_str()
                    && !t.is_empty()
                {
                    let id = part["id"].as_str();
                    if let Some(yeni) = id
                        && let Some(eski) = &self.son_metin_id
                        && eski != yeni
                    {
                        o.push(Olay::Metin("\n\n".into()));
                    }
                    if let Some(yeni) = id {
                        self.son_metin_id = Some(yeni.to_string());
                    }
                    o.push(Olay::Metin(t.to_string()));
                }
            }
            Some("tool_use") => {
                let tool = part["tool"].as_str().unwrap_or(t!("tool", "araç")).to_string();
                let call = part["callID"].as_str().unwrap_or("");
                let state = &part["state"];
                let ozet = state["title"]
                    .as_str()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| arac_ozeti(&state["input"]));
                self.arac_basladi(call, tool.clone(), ozet, o);
                let durum = state["status"].as_str();
                let hata_var = !state["error"].is_null() && state["error"].as_str() != Some("");
                let sonuc_var = state.get("output").is_some() || hata_var || matches!(durum, Some("completed" | "error" | "failed"));
                if sonuc_var {
                    let metin = if hata_var && state.get("output").map(deger_metin).unwrap_or_default().trim().is_empty() {
                        deger_metin(&state["error"])
                    } else if state.get("output").is_some() {
                        deger_metin(&state["output"])
                    } else {
                        deger_metin(&state["error"])
                    };
                    let hata = hata_var || matches!(durum, Some("error" | "failed"));
                    self.arac_sonucu(if call.is_empty() { None } else { Some(call) }, Some(tool), metin, hata, o);
                }
            }
            Some("step_finish") => {
                let reason = part["reason"].as_str().unwrap_or("stop");
                self.maliyet_ekle(part["cost"].as_f64());
                let t = &part["tokens"];
                let giris = u64_al(t, "input").unwrap_or(0);
                let cikis = u64_al(t, "output").unwrap_or(0);
                let akil = u64_al(t, "reasoning").unwrap_or(0);
                let toplam = u64_al(t, "total").or_else(|| Some(giris.saturating_add(cikis).saturating_add(akil)));
                self.giris_ekle(Some(giris));
                self.cikis_ekle(Some(cikis.saturating_add(akil)));
                self.toplam_ekle(toplam);
                if reason != "tool-calls" {
                    let basarili = !self.hata_var;
                    o.push(Olay::Bitis(self.bitis_olustur(basarili, false)));
                    self.bitti = true;
                }
            }
            Some("error") => {
                let mesaj = if !v["error"].is_null() {
                    deger_metin(&v["error"])
                } else if !v["message"].is_null() {
                    deger_metin(&v["message"])
                } else {
                    deger_metin(part)
                };
                let mesaj = if mesaj.trim().is_empty() { t!("DeepSeek error", "DeepSeek hatası").into() } else { kisalt(&mesaj, 400) };
                self.hata_yaz(mesaj, o);
            }
            _ => {}
        }
    }
}

/// Dışarıya açık sarmalayıcı: ayrıştırıcı durumunu `kutu` içinde tutar.
pub struct AkisAyristirici {
    ic: Ayristirici,
}

impl AkisAyristirici {
    pub fn yeni(saglayici: Saglayici) -> Self {
        AkisAyristirici { ic: Ayristirici::yeni(saglayici) }
    }
    pub fn satir(&mut self, satir: &str) -> Vec<Olay> {
        self.ic.satir(satir)
    }
    pub fn kapanis(&mut self, cikis_basarili: bool, iptal: bool) -> Vec<Olay> {
        self.ic.kapanis(cikis_basarili, iptal)
    }
    pub fn hata_var(&self) -> bool {
        self.ic.hata_var()
    }
    pub fn bitti(&self) -> bool {
        self.ic.bitti()
    }
}
