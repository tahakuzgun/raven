//! `RavenVideoEditor.exe`: pencere programı (konsol açmaz).
#![windows_subsystem = "windows"]

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // `--goruntu x.png [...]`: pencere açmadan arayüzün resmini çizer (kontrol ve ölçüm için).
    let sonuc = if a.first().is_some_and(|x| x == "--goruntu") {
        raven_uygulama::arayuz::goruntu::calistir(&a[1..])
    } else {
        raven_uygulama::arayuz::calistir(a.first().map(std::path::PathBuf::from))
    };
    if let Err(e) = sonuc {
        let _ = std::fs::write(raven_model::oturum::veri_klasoru().join("hata.txt"), format!("{e:#}"));
    }
}
