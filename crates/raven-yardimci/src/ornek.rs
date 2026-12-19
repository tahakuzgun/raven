//! Eski videodan ÖRNEK ALMA (kopyalama değil) ve maç verisinde tek alan düzeltme.
//! `raven sahne` bir gol sahnesi için 35 bin harf döker; burada yalnız varsayılandan farklı olan yazılır.

use anyhow::{Context, Result, anyhow, bail};
use raven_model::{Icerik, Proje};
use serde_json::{Map, Value};

/// Sayıları üç haneye yuvarlar, anahtar kare listesini `0:0,1.5:1` biçimine indirir.
fn sadelestir(v: &mut Value) {
    match v {
        Value::Number(n) if n.is_f64() => {
            let x = (n.as_f64().unwrap_or(0.0) * 1000.0).round() / 1000.0;
            *v = if x.fract() == 0.0 && x.abs() < 1e12 { Value::from(x as i64) } else { Value::from(x) };
        }
        Value::Array(a) => {
            let anahtar = !a.is_empty() && a.iter().all(|e| e.as_object().is_some_and(|o| o.contains_key("t") && o.contains_key("d")));
            a.iter_mut().for_each(sadelestir);
            if anahtar {
                *v = Value::String(a.iter().map(|e| format!("{}:{}", e["t"], e["d"])).collect::<Vec<_>>().join(","));
            }
        }
        Value::Object(o) => o.values_mut().for_each(sadelestir),
        _ => {}
    }
}

fn nesne(v: Value) -> Map<String, Value> {
    match v {
        Value::Object(o) => o,
        _ => Map::new(),
    }
}

/// Sahne verilmezse projenin sahne listesi, verilirse o sahnenin kısa dökümü.
pub fn dok(p: &Proje, sahne: Option<&str>) -> Result<String> {
    let Some(id) = sahne else {
        let mut m = format!("# {} sahneleri\n", p.ad);
        for s in &p.sahneler {
            let k: Vec<&str> = s.katmanlar.iter().map(|k| k.id.as_str()).collect();
            m += &format!("{} {:.1} sn \"{}\": {}\n", s.id, s.sure, s.ad, k.join(" "));
        }
        return Ok(m);
    };
    let s = p.sahneler.iter().find(|s| s.id == id).ok_or_else(|| {
        anyhow!("'{id}' sahnesi yok. Sahneler: {}", crate::komut::kimlikler(p.sahneler.iter().map(|s| s.id.clone())))
    })?;
    let klasor = s.katmanlar.iter().find_map(|k| match &k.icerik {
        Icerik::Betik { ayar, .. } => ayar.get("klasor").and_then(Value::as_str),
        _ => None,
    });
    let mut m = format!("# ÖRNEK (kopyalama, bak ve yeni olaya göre yaz): {} {:.2} sn \"{}\"\n", s.id, s.sure, s.ad);
    if let Some(k) = klasor {
        m += &format!("# maç katmanlarının klasor değeri: {k}\n");
    }
    // Aynı türden ikinci maç katmanında yalnız fark yazılır (kale yakın çekimi genelde üç kopyadır).
    let mut ilkler: Vec<(String, String, Map<String, Value>)> = Vec::new();
    for k in &s.katmanlar {
        let tam = nesne(serde_json::to_value(k)?);
        let bos = nesne(serde_json::to_value(crate::kisa::bos_katman(&k.id, k.icerik.clone()))?);
        let mut dis: Value = Value::Object(tam.iter().filter(|(a, d)| *a != "icerik" && *a != "id" && bos.get(*a) != Some(*d)).map(|(a, d)| (a.clone(), d.clone())).collect());
        sadelestir(&mut dis);
        let dis = if dis.as_object().is_some_and(Map::is_empty) { String::new() } else { format!(" {dis}") };
        if let Icerik::Betik { ad, ayar } = &k.icerik {
            let mut a = ayar.clone();
            sadelestir(&mut a);
            let mut a = nesne(a);
            if a.get("klasor").and_then(Value::as_str) == klasor {
                a.remove("klasor");
            }
            match ilkler.iter().find(|x| &x.0 == ad) {
                Some((_, ilk_id, ilk)) => {
                    let mut fark: Map<String, Value> = a.iter().filter(|(x, d)| ilk.get(*x) != Some(*d)).map(|(x, d)| (x.clone(), d.clone())).collect();
                    for x in ilk.keys().filter(|x| !a.contains_key(*x)) {
                        fark.insert(x.clone(), Value::Null);
                    }
                    m += &format!("{} {ad}{dis} = {ilk_id} ile aynı, fark: {}\n", k.id, Value::Object(fark));
                }
                None => {
                    m += &format!("{} {ad}{dis} {}\n", k.id, Value::Object(a.clone()));
                    ilkler.push((ad.clone(), k.id.clone(), a));
                }
            }
        } else {
            let mut i = serde_json::to_value(&k.icerik)?;
            sadelestir(&mut i);
            let mut i = nesne(i);
            let tur = i.remove("tur").and_then(|t| t.as_str().map(str::to_string)).unwrap_or_default();
            m += &format!("{} {tur}{dis} {}\n", k.id, Value::Object(i));
        }
    }
    Ok(m)
}

/// Dizide öğe: sıra numarası, `kim`/`ad` değeri ya da aynı addan n'incisi için `ad#n`.
fn sira(a: &[Value], parca: &str) -> Result<usize> {
    if let Ok(i) = parca.parse::<usize>() {
        return if i < a.len() { Ok(i) } else { bail!("{i}. öğe yok, {} öğe var (0'dan)", a.len()) };
    }
    let (ad, n) = match parca.rsplit_once('#') {
        Some((ad, n)) => (ad, Some(n.parse::<usize>().context("# sonrası sayı olmalı")?)),
        None => (parca, None),
    };
    let uyan: Vec<usize> = (0..a.len()).filter(|&i| ["kim", "ad"].iter().any(|x| a[i].get(x).and_then(Value::as_str) == Some(ad))).collect();
    match n {
        Some(n) => uyan.get(n.wrapping_sub(1)).copied().ok_or_else(|| anyhow!("'{ad}' {} tane, #{n} yok", uyan.len())),
        None if uyan.len() == 1 => Ok(uyan[0]),
        None if uyan.is_empty() => {
            let var: Vec<&str> = a.iter().filter_map(|x| x.get("kim").or_else(|| x.get("ad")).and_then(Value::as_str)).collect();
            bail!("'{ad}' yok. Olanlar: {}", var.join(", "))
        }
        None => bail!("'{ad}' {} tane: {ad}#1 .. {ad}#{} yaz", uyan.len(), uyan.len()),
    }
}

/// `oyuncular.barisL.cevrim` gibi bir yola yazar (`None` siler). Yeni alan açıldıysa `true`.
pub fn veri_yaz(kok: &mut Value, yol: &str, deger: Option<Value>) -> Result<bool> {
    let parcalar: Vec<&str> = yol.split('.').collect();
    let (son, ara) = parcalar.split_last().context("alan yolu boş")?;
    let mut v = kok;
    for p in ara {
        v = match v {
            Value::Object(o) => {
                let var = o.keys().cloned().collect::<Vec<_>>().join(", ");
                o.get_mut(*p).ok_or_else(|| anyhow!("'{p}' alanı yok. Alanlar: {var}"))?
            }
            Value::Array(a) => {
                let i = sira(a, p)?;
                &mut a[i]
            }
            _ => bail!("'{p}' öncesi liste ya da nesne değil"),
        };
    }
    match (v, deger) {
        (Value::Object(o), Some(d)) => Ok(o.insert(son.to_string(), d).is_none()),
        (Value::Object(o), None) => o.remove(*son).map(|_| false).ok_or_else(|| anyhow!("'{son}' alanı yok")),
        (Value::Array(a), Some(d)) if *son == "+" => {
            a.push(d);
            Ok(false)
        }
        (Value::Array(a), d) => {
            let i = sira(a, son)?;
            match d {
                Some(d) => a[i] = d,
                None => {
                    a.remove(i);
                }
            }
            Ok(false)
        }
        _ => bail!("'{son}' yazılacak yer liste ya da nesne değil"),
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use serde_json::json;

    #[test]
    fn tek_alan_duzeltme() {
        let mut v = json!({"gol": 1.0, "oyuncular": [{"kim": "baris"}, {"kim": "aeks"}, {"kim": "aeks", "boy": 1.8}]});
        assert!(veri_yaz(&mut v, "oyuncular.baris.cevrim", Some(json!(2.6))).unwrap());
        assert!(!veri_yaz(&mut v, "gol", Some(json!(1.4))).unwrap());
        assert!(veri_yaz(&mut v, "oyuncular.aeks.boy", Some(json!(1.9))).is_err());
        veri_yaz(&mut v, "oyuncular.aeks#2.boy", None).unwrap();
        veri_yaz(&mut v, "oyuncular.0", None).unwrap();
        assert_eq!(v, json!({"gol": 1.4, "oyuncular": [{"kim": "aeks"}, {"kim": "aeks"}]}));
    }

    #[test]
    fn anahtar_kare_kisalir() {
        let mut v = json!([{"t": 0.0, "d": 0.0, "e": "yumusak"}, {"t": 0.95000001, "d": 1.0, "e": "yumusak"}]);
        sadelestir(&mut v);
        assert_eq!(v, json!("0:0,0.95:1"));
    }
}
