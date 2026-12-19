# Gömülü betik: Raven `altyazi` crate'i bunu çalışma anında geçici klasöre yazar ve `python -u` ile çağırır.
# `python -I` KULLANILMAZ (faster-whisper bozulur). Argüman: UTF-8 JSON ayar dosyası.
# Çıktı: satır satır JSON olayları (hazir, ilerleme, segment, kelime, bitti, hata).
import sys, os, json


def yaz(deger):
    sys.stdout.write(json.dumps(deger, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def main():
    try:
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass
    if len(sys.argv) < 2:
        yaz({"olay": "hata", "kod": "arguman", "mesaj": "ayar dosyasi verilmedi"})
        return 2
    try:
        with open(sys.argv[1], "r", encoding="utf-8") as f:
            ayar = json.load(f)
    except Exception as e:
        yaz({"olay": "hata", "kod": "ayar", "mesaj": "ayar dosyasi okunamadi: %s" % e})
        return 2
    try:
        from faster_whisper import WhisperModel
    except Exception as e:
        yaz({"olay": "hata", "kod": "faster_whisper_yok", "mesaj": "faster-whisper kurulu degil: %s" % e})
        return 3
    try:
        import psutil
        p = psutil.Process(os.getpid())
        p.nice(psutil.IDLE_PRIORITY_CLASS)
        p.cpu_affinity([0, 1])
    except Exception:
        pass

    dosya = ayar.get("dosya")
    model_adi = ayar.get("model") or "small"
    dil = ayar.get("dil") or None
    ipucu = ayar.get("ipucu") or None
    if not dosya or not os.path.isfile(dosya):
        yaz({"olay": "hata", "kod": "dosya", "mesaj": "dosya yok: %s" % dosya})
        return 2
    try:
        model = WhisperModel(model_adi, device="cpu", compute_type="int8", cpu_threads=2)
    except Exception as e:
        yaz({"olay": "hata", "kod": "model", "mesaj": "model yuklenemedi (%s): %s" % (model_adi, e)})
        return 4
    try:
        segmentler, bilgi = model.transcribe(
            dosya,
            language=dil,
            word_timestamps=True,
            vad_filter=True,
            initial_prompt=ipucu,
        )
    except Exception as e:
        yaz({"olay": "hata", "kod": "cevirme", "mesaj": "yaziya cevirme baslamadi: %s" % e})
        return 5
    sure = float(getattr(bilgi, "duration", 0.0) or 0.0)
    algilanan_dil = getattr(bilgi, "language", None) or dil
    yaz({"olay": "hazir", "model": model_adi, "dil": algilanan_dil, "sure": sure})
    son_yuzde = -1.0
    try:
        for s in segmentler:
            bas = float(getattr(s, "start", 0.0) or 0.0)
            son = float(getattr(s, "end", bas) or bas)
            metin = (getattr(s, "text", "") or "").strip()
            yaz({"olay": "segment", "bas": bas, "son": son, "metin": metin})
            for w in (getattr(s, "words", None) or []):
                kelime = (getattr(w, "word", "") or "").strip()
                if not kelime:
                    continue
                wb = float(getattr(w, "start", bas) or bas)
                ws = float(getattr(w, "end", wb) or wb)
                yaz({"olay": "kelime", "w": kelime, "bas": wb, "bitis": ws})
            if sure > 0 and son > 0:
                yuzde = max(0.0, min(99.0, son / sure * 100.0))
                if yuzde > son_yuzde:
                    son_yuzde = yuzde
                    yaz({"olay": "ilerleme", "yuzde": yuzde})
    except Exception as e:
        yaz({"olay": "hata", "kod": "cevirme", "mesaj": "yaziya cevirme yarida kaldi: %s" % e})
        return 6
    yaz({"olay": "ilerleme", "yuzde": 100.0})
    yaz({"olay": "bitti", "sure": sure, "dil": algilanan_dil})
    return 0


if __name__ == "__main__":
    sys.exit(main())
