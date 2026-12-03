# VideoShrink

![VideoShrink interfeysi](docs/screenshot.png)

ffmpeg asosidagi video siqish vositasi — **Tauri 2 (Rust) + HTML/CSS/JS**.
macOS, Windows va Linux uchun. Bir necha yuz megabaytlik videolarni tez, sifatni
nazorat qilib kichraytiradi.

## Nima qiladi

- **Yuklash**: drag & drop yoki fayl tanlash, bir nechta fayl navbat bilan
- **Kesish**: timeline'da boshi/oxirini belgilash
- **Sifat**: CRF 18–32 (qo'lda) yoki **maqsad hajm** (masalan, Telegram uchun 49 MB) — 2-pass kodlash
- **Ruxsat**: asl / 1080p / 720p / 480p / 360p
- **FPS**: asl / 60 / 30 / 24 / 15 / **1** (slayd-shou)
- **Kadr**: markazdan 1:1 / 4:5 / 9:16 / 16:9; **aylantirish** 90° / 180° / 270°
- **Ijro tezligi**: 0.5× – 4× (ovoz toni saqlanadi)
- **Ovoz ajratish**: MP3 yoki M4A
- **GPU kodlash**: VideoToolbox / NVENC / QSV / AMF / VAAPI — faqat CRF rejimida;
  ishlaydigani sinov kodlashi bilan aniqlanadi
- **Sozlamalar eslab qolinadi**, o'z presetlaringizni saqlash mumkin
- **Kodek**: H.264 (mp4), H.265 (mp4), VP9 (webm)
- **Ovoz**: 128k / 96k / 64k / butunlay o'chirish
- **Presetlar**: Original sifat, Telegram, Reels, YouTube, Eng kichik
- **Taxminiy hajm** — ishga tushirishdan oldin
- **Progress**: foiz, tezlik, qolgan vaqt; bekor qilish
- **Batch**: butun navbatni ketma-ket siqish
- **Tillar**: o'zbekcha / ruscha (yuqoridagi sozlamalar tugmasi); matnlar `ui/i18n.js` da,
  tarjima to'liqligi `npm test` bilan tekshiriladi
- **Auto-update**: yangi versiya chiqsa, ilova o'zi yangilanadi

## ffmpeg

Ilova **o'zi bilan ffmpeg va ffprobe olib yuradi** — foydalanuvchi hech narsa
o'rnatmaydi. Binarlar `src-tauri/binaries/` ga `npm run prepare:ffmpeg` orqali
`ffmpeg-static` / `@ffprobe-installer/ffprobe` paketlaridan ko'chiriladi (har bir OS uchun
o'z binari).

Izlash tartibi:

1. `VIDEOSHRINK_FFMPEG_DIR` muhit o'zgaruvchisi (override)
2. Ilova resurslari ichidagi `binaries/` (asosiy yo'l)
3. `PATH`
4. Odatiy joylar: `/opt/homebrew/bin`, `/usr/local/bin`, `/usr/bin`, `C:\ffmpeg\bin`

## Ishga tushirish

```bash
npm install
npm run dev        # rivojlanish rejimi (ffmpeg avtomatik tayyorlanadi)
npm run build      # .app / .msi / .deb / .AppImage yig'ish
```

`npm run dev` va `npm run build` oldidan `prepare:ffmpeg` avtomatik ishlaydi.
Qo'lda: `npm run prepare:ffmpeg`.

## Testlar

```bash
cargo test -p ffmpeg-core
```

Yadro CLI orqali ham ishlaydi (GUI'siz, avtomatlashtirish uchun):

```bash
cargo run -p ffmpeg-core --bin vs-cli -- probe video.mp4
cargo run -p ffmpeg-core --bin vs-cli -- run spec.json
```

## Arxitektura

```
video-shrink/
├── core/                  # ffmpeg bilan ishlash (Tauri'ga bog'liq emas)
│   └── src/lib.rs         # probe, build_plan, run, progress
├── src-tauri/             # Tauri qobig'i
│   ├── src/main.rs        # komandalar + hodisalar
│   └── binaries/          # bundle qilinadigan ffmpeg/ffprobe
├── ui/                    # interfeys (build qadamisiz)
│   ├── index.html
│   ├── styles.css
│   └── app.js
└── .github/workflows/     # 4 platforma uchun CI build
```

Nega shunday:

- **`core` alohida krate** — ffmpeg logikasi GUI'siz test qilinadi va CLI'da ishlaydi
- **UI sof HTML/CSS/JS** — build qadami yo'q, tez iteratsiya, kichik hajm
- **Tauri** — Electron emas: tizimning o'z WebView'idan foydalanadi

## Xotira (RAM) — nega Tauri?

| Yondashuv | Taxminiy RAM | Holat |
|---|---|---|
| **Tauri** (bizda) | ~120–250 MB | ✅ tanlangan |
| Electron | ~300–500 MB | ❌ og'ir, Chromium bilan birga keladi |
| Flutter desktop | ~150–300 MB | ❌ o'z dvigateli |
| Qt / QML | ~100–200 MB | ⚠️ C++ murakkabligi |
| **egui / Slint (sof Rust)** | ~50–120 MB | ⚠️ eng yengil, lekin video preview va chiroyli UI qiyin |
| Terminal (CLI) | ~20–40 MB | ✅ eng yengil, lekin UI yo'q |

Tauri macOS'da **WKWebView**, Windows'da **WebView2**, Linux'da **WebKitGTK**
ishlatadi — bular tizimda allaqachon bor va umumiy xotirani bo'lishadi.
Shuning uchun Electron'ga qaraganda 2–4× kam RAM yeydi.

Agar keyinchalik RAM kritik bo'lsa: UI'ni **Slint** yoki **egui** ga ko'chirish
mumkin (Rust yadro o'zgarmaydi), lekin video preview uchun native dekodlash
kerak bo'ladi — bu alohida loyiha hajmidagi ish.

Qo'shimcha tejamkorlik (allaqachon qilingan):

- thumbnail'lar bir vaqtda ko'pi bilan 2 ta generatsiya qilinadi
- video oldindan yuklanmaydi (`preload="metadata"`), faqat tanlanganda ochiladi
- navbatda 100 ta fayl bo'lsa ham xotira o'smaydi (faqat matn + thumbnail)

## Auto-update (yangilanish xizmati)

`tauri-plugin-updater` ulangan:

1. Ilova ishga tushganda `latest.json` ni tekshiradi
2. Yangi versiya bo'lsa — pastda "Yangi versiya — Yangilash" banneri chiqadi
3. Yuklab olish jarayoni foizda ko'rinadi, tugagach ilova qayta ishga tushadi
4. Imzo (minisign) bilan tekshiriladi — soxta yangilanish o'rnatilmaydi

### Kalitlar

```bash
npx tauri signer generate -w .secrets/videoshrink.key
```

- **Maxfiy kalit**: `.secrets/videoshrink.key` — git'ga tushmaydi (`.gitignore`)
- **Ommaviy kalit**: `tauri.conf.json → plugins.updater.pubkey` da
- Lokal build'da `scripts/build.mjs` kalitni avtomatik oladi
- CI'da GitHub secrets orqali:

| Secret | Qiymat |
|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | `.secrets/videoshrink.key` ichidagi matn |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | parol (bo'sh bo'lsa ham qo'shing) |

### Endpoint

```json
"endpoints": ["https://github.com/rusthype/video-shrink/releases/latest/download/latest.json"]
```

Yangi versiya chiqarish: `tauri.conf.json` va `package.json` da versiyani oshiring,
`git tag v0.1.1 && git push origin v0.1.1`. CI **draft** release yaratadi —
ilovalar yangilanishni release **Publish** qilingandan keyin ko'radi.

## Cross-platform tarqatish

`.github/workflows/build.yml` — GitHub Actions matrix:

| Runner | Natija |
|---|---|
| `macos-15-intel` | Intel Mac `.dmg` |
| `macos-latest` | Apple Silicon `.dmg` |
| `ubuntu-22.04` | `.deb` + `.AppImage` |
| `windows-latest` | `.msi` + `.exe` |

Har bir runner o'z platformasi uchun ffmpeg binarlarini avtomatik yuklaydi.
Artifaktlar Actions → Artifacts bo'limida; `v*` tegi push qilinsa — Release'ga
ham qo'shiladi.

Lokal (macOS):

```bash
npm run build     # imzolash kaliti .secrets/ dan avtomatik olinadi
open target/release/bundle/macos/VideoShrink.app
```

## O'rnatish

[Releases](https://github.com/rusthype/video-shrink/releases) sahifasidan o'z
tizimingizga mos faylni yuklang.

- **macOS**: ilova faqat ad-hoc imzolangan (notarization yo'q). Birinchi ochishda
  bloklansa: `xattr -dr com.apple.quarantine /Applications/VideoShrink.app`
- **Windows**: SmartScreen so'rasa — "More info → Run anyway"
- **Linux**: `.deb` yoki `.AppImage`. GPU (VAAPI) uchun tizimda `ffmpeg` va
  videokarta drayveri bo'lishi kerak (ichki ffmpeg'da VAAPI yo'q)

## Sinov holati

- macOS (Apple Silicon): kodlash, VideoToolbox, crop/aylantirish/tezlik, MP3/M4A
- Linux (Debian 13, Intel UHD 730): `.deb` build, VAAPI H.264/H.265, GUI'da siqish
- Windows: faqat CI build; qo'lda hali sinalmagan

## Litsenziya eslatmasi

Ilova ichida `ffmpeg` va `ffprobe` binarlari keladi (`ffmpeg-static`,
`@ffprobe-installer`). Ular **GPL** ostida tarqatiladi — ichki foydalanish uchun muammo yo'q, lekin ommaviy tarqatsangiz,
GPL shartlariga (manba kodi taklifi) rioya qilish kerak.
Manba kodi: [ffmpeg.org](https://ffmpeg.org/download.html), binarlar:
[ffmpeg-static](https://github.com/eugeneware/ffmpeg-static),
[@ffprobe-installer](https://github.com/SavageCore/node-ffprobe-installer).

## Yo'l xaritasi

- [x] ffmpeg'ni ilova ichiga bundle qilish (macOS/Windows/Linux)
- [x] macOS/Windows/Linux uchun CI build
- [x] Auto-update xizmati (Tauri updater + imzo + latest.json)
- [ ] Windows'da qo'lda sinash
- [x] Updater endpoint'i repo'ga ulangan
- [x] Crop, aylantirish, tezlik
- [ ] Video birlashtirish
- [x] Ovoz ajratish (mp3/m4a)
- [ ] Subtitr
- [x] Hardware tezlashuv (macOS va Linux VAAPI sinalgan; Windows GPU hali sinalmagan)
- [x] Sozlamalarni eslab qolish va o'z presetlari
- [ ] Kod imzolash (Apple notarization, Windows sertifikati)
