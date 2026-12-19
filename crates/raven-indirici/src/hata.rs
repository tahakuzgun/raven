//! yt-dlp hata çıktısını Türkçe, ne yapılacağını söyleyen kısa mesaja çevirir.

/// stderr metninden anlamlı bir Türkçe hata üretir. Tanınmayan hata ise son anlamlı satırı verir.
pub fn cevir(stderr: &str) -> String {
    let kucuk = stderr.to_lowercase();
    let var = |parca: &str| kucuk.contains(parca);
    let cevap = if var("unsupported url") {
        "Bu bağlantı desteklenmiyor: adresin tam video sayfası bağlantısı olduğundan emin ol."
    } else if var("not available in your country")
        || var("geo restrict")
        || var("geo-restrict")
        || var("blocked it in your country")
        || var("available in your country")
        || var("not available in your region")
        || var("cannot be watched in your location")
    {
        "Bu video bölgeye kapalı. Farklı bir ağ ya da VPN ile deneyebilirsin."
    } else if var("private video") || var("this video is private") {
        "Bu video gizli. Bağlantıyı paylaşan kişiden herkese açık hâlini iste."
    } else if var("age-restricted") || var("age restricted") || var("confirm your age") {
        "Bu video yaş sınırlı. Yaş doğrulaması yapılmış bir tarayıcının çerezleriyle dene: `yt-dlp --cookies-from-browser chrome`."
    } else if var("sign in to confirm you're not a bot") || var("confirm you're not a bot") {
        "YouTube bot doğrulaması istiyor. Tarayıcı çerezleriyle dene: `yt-dlp --cookies-from-browser chrome`."
    } else if var("video unavailable")
        || var("has been removed")
        || var("no longer available")
        || var("copyright")
        || var("this video is not available")
    {
        "Video kaldırılmış ya da erişilemiyor (silinmiş, özel veya telif nedeniyle olabilir)."
    } else if var("requested format is not available") || var("format is not available") {
        "İstenen çözünürlük/biçim yok. Başka bir çözünürlük seç ya da yt-dlp'yi güncelle: `yt-dlp -U`."
    } else if (var("ffmpeg") && (var("not found") || var("not installed") || var("cannot")))
        || var("ffprobe")
    {
        "ffmpeg bulunamadı: ffmpeg'i kurup PATH'e ekle (birleştirme ve MP3 dönüştürme için gerekli)."
    } else if var("please update") || var("outdated") || var("you are using an old") {
        "yt-dlp güncel değil: `yt-dlp -U` ile güncelle."
    } else if var("unable to extract") || var("failed to extract") || var("no video formats") {
        "Video bilgisi okunamadı. yt-dlp güncel değil olabilir: `yt-dlp -U`."
    } else if var("http error 404") {
        "Video bulunamadı (404). Bağlantının doğru olduğundan emin ol."
    } else if var("http error 403") || var("forbidden") {
        "Sunucu erişimi reddetti (403). Genelde yt-dlp eski kalınca olur: yt-dlp'yi güncelleyip yeniden dene. Giriş isteyen sitede tarayıcı çerezlerini aç."
    } else if var("no space left") || var("disk full") || var("not enough space") {
        "Diskte yeterli yer yok. Hedef klasörde yer aç."
    } else if var("permission denied") || var("access is denied") || var("winerror 5") {
        "Hedef klasöre yazılamıyor. Klasör izinlerini kontrol et ya da başka bir klasör seç."
    } else if var("timed out")
        || var("timeout")
        || var("getaddrinfo")
        || var("name resolution")
        || var("unable to download webpage")
        || var("connection")
        || var("network is unreachable")
    {
        "İnternet bağlantısı kurulamadı ya da zaman aşımı oldu. Bağlantını kontrol edip yeniden dene."
    } else {
        let son = stderr
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("WARNING"))
            .next_back()
            .unwrap_or("bilinmeyen hata");
        return format!("İndirme başarısız: {son}");
    };
    cevap.to_string()
}

#[cfg(test)]
mod testler {
    use super::*;

    #[test]
    fn belli_hatalar() {
        assert!(cevir("ERROR: Unsupported URL: x").contains("desteklenmiyor"));
        assert!(cevir("ERROR: The uploader has not made this video available in your country").contains("bölgeye kapalı"));
        assert!(cevir("ERROR: Private video. Sign in").contains("gizli"));
        assert!(cevir("ERROR: [youtube] x: Requested format is not available").contains("yt-dlp -U"));
        assert!(cevir("ERROR: ffmpeg not found. Please install").contains("ffmpeg bulunamadı"));
        assert!(cevir("ERROR: You are using an outdated version, please update").contains("güncel değil"));
        assert!(cevir("ERROR: Unable to download webpage: <urlopen error timed out>").contains("bağlantı"));
    }

    #[test]
    fn bilinmeyen_hata_son_satiri_verir() {
        let m = cevir("WARNING: bir şey\nERROR: garip bir durum\n");
        assert_eq!(m, "İndirme başarısız: ERROR: garip bir durum");
        assert!(cevir("").starts_with("İndirme başarısız"));
    }
}
