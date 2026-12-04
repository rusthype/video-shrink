"use strict";

/* Matn kaliti — o'zbekcha manba satr. Yangi til = yana bitta lug'at.
   `npm test` har bir manba satrning tarjimasi borligini tekshiradi. */

const LANG_KEY = "vs.lang";

const RU = {
  // sarlavha va sozlamalar oynasi
  "ffmpeg bilan tez va sifatli siqish": "быстрое и качественное сжатие на ffmpeg",
  "Yangilanishni tekshirish": "Проверить обновления",
  "Ilova sozlamalari": "Настройки приложения",
  "Til": "Язык",
  "Yopish": "Закрыть",
  "Tekshirilmoqda…": "Проверка…",

  // navbat va preview
  "Navbat": "Очередь",
  "Video qo'shish (⌘O)": "Добавить видео (⌘O)",
  "Videoni tashlang": "Перетащите видео",
  "yoki": "или",
  "fayl tanlang": "выберите файл",
  "Navbat bo'sh": "Очередь пуста",
  "Videoni tanlang": "Выберите видео",
  "oldindan ko'rish va kesish shu yerda": "здесь предпросмотр и обрезка",
  "Ijro etish": "Воспроизвести",
  "Bu format ijro etilmaydi: kadrlar ko'rsatiladi (ovozsiz)": "Формат не воспроизводится: показываются кадры (без звука)",
  "Ijro (Space)": "Воспроизвести (Space)",
  "Kesish": "Обрезка",
  "(ixtiyoriy)": "(необязательно)",
  "davomiylik {time}": "длительность {time}",
  "Video tanlang": "Выберите видео",
  "Olib tashlash": "Убрать",
  "o'qilmoqda…": "чтение…",
  "tayyor · {size}": "готово · {size}",
  "xato": "ошибка",
  "bekor qilindi": "отменено",

  // kodlash sozlamalari
  "Sozlamalar": "Параметры",
  "Tayyor profil": "Готовый профиль",
  "Original sifat": "Исходное качество",
  "Eng kichik": "Самый маленький",
  "Preset nomi": "Название пресета",
  "Saqlash": "Сохранить",
  "+ O'z presetim": "+ Свой пресет",
  "O'chirish": "Выкл",
  "{name} presetini o'chirish": "Удалить пресет {name}",
  "Presetni o'chirish": "Удалить пресет",
  "Rejim": "Режим",
  "Sifat (CRF)": "Качество (CRF)",
  "Maqsad hajm": "Целевой размер",
  "Telegram limiti — 50 MB": "Лимит Telegram — 50 MB",
  "yuqori sifat, katta hajm": "высокое качество, большой файл",
  "muvozanatli sifat": "сбалансированное качество",
  "23 — muvozanatli sifat": "23 — сбалансированное качество",
  "kichik hajm, o'rtacha sifat": "маленький файл, среднее качество",
  "juda kichik hajm": "очень маленький файл",
  "Ruxsat": "Разрешение",
  "Asl": "Исх.",
  "1 fps — slayd-shou": "1 fps — слайд-шоу",
  "Format / kodek": "Формат / кодек",
  "Faqat ovozni ajratib olish": "Извлечь только звук",
  "Ovoz": "Звук",
  "Kadr (markazdan kesish)": "Кадр (обрезка по центру)",
  "Aylantirish (soat yo'nalishida)": "Поворот (по часовой)",
  "Ijro tezligi": "Скорость воспроизведения",
  "Kodlovchi": "Кодировщик",
  "CPU (sifatli)": "CPU (качество)",
  "GPU (tez)": "GPU (быстро)",
  "GPU tekshirilmoqda…": "Проверка GPU…",
  "Maqsad hajm rejimi faqat CPU'da ishlaydi": "Режим целевого размера работает только на CPU",
  "VP9 uchun GPU yo'q": "Для VP9 нет GPU-кодировщика",
  "Bu kompyuterda mos GPU kodlovchi topilmadi": "На этом компьютере нет подходящего GPU-кодировщика",
  "{encoder}: ancha tez, fayl biroz kattaroq bo'lishi mumkin": "{encoder}: заметно быстрее, файл может быть больше",
  "GPU mavjud: {encoder}": "GPU доступен: {encoder}",
  "Kodlash tezligi": "Скорость кодирования",
  "Tez": "Быстро",
  "Balans": "Баланс",
  "Sekin": "Медленно",
  "Natija fayli": "Файл результата",
  "Saqlash joyini tanlash": "Выбрать место сохранения",

  // qayta siqmasdan qirqish, bo'laklash, birlashtirish
  "Nusxa": "Копия",
  "Qayta siqmasdan qirqish": "Обрезка без перекодирования",
  "Qayta siqilmaydi: sifat o'zgarmaydi va juda tez. Boshlanish oldingi kalit kadrga suriladi.":
    "Без перекодирования: качество не меняется и очень быстро. Начало сдвигается к предыдущему ключевому кадру.",
  "Bo'laklarga bo'lish": "Разделить на части",
  "Yo'q": "Нет",
  "Telegram: bot orqali 50 MB, oddiy yuborishda 2000 MB": "Telegram: через бота 50 MB, обычная отправка 2000 MB",
  "Birlashtirish": "Объединить",
  "Navbat tartibida, qayta siqmasdan bitta faylga": "В порядке очереди, без перекодирования, в один файл",
  "Yuqoriga surish": "Переместить выше",
  "Birlashtirilmoqda…": "Объединение…",
  "Nusxalanmoqda…": "Копирование…",
  "nusxa (sifat o'zgarmaydi)": "копия (качество не меняется)",
  "ovozsiz": "без звука",
  "bo'laklar {mb} MB": "части по {mb} MB",
  "{count} qism": "частей: {count}",
  "tayyor · {count} qism · {size}": "готово · частей: {count} · {size}",
  "{name} tayyor — {count} qism, {size}": "{name} готов — частей: {count}, {size}",

  // pastki panel
  "Taxminiy natija": "Примерный результат",
  "video o'qilmoqda…": "видео читается…",
  "video tanlanmagan": "видео не выбрано",
  "maqsad {mb} MB": "цель {mb} MB",
  "asl ruxsat": "исходное разрешение",
  "asl fps": "исходный fps",
  "kadr {crop}": "кадр {crop}",
  "faqat ovoz · {codec} {kbps}k": "только звук · {codec} {kbps}k",
  "Bekor qilish": "Отменить",
  "Siqishni boshlash": "Начать сжатие",
  "Siqilmoqda…": "Сжатие…",
  "{speed}× tezlik": "скорость {speed}×",
  "~{time} qoldi": "осталось ~{time}",

  // yangilanish
  "Yangi versiya —": "Новая версия —",
  "Yangilash": "Обновить",
  "Yuklab olish uchun \"Yangilash\" tugmasini bosing": "Нажмите «Обновить», чтобы скачать",
  "Yuklab olish uchun \"Yangilash\"ni bosing": "Нажмите «Обновить», чтобы скачать",
  "Yuklanmoqda…": "Загрузка…",
  "Sizda eng so'nggi versiya o'rnatilgan": "У вас установлена последняя версия",

  // xabarlar
  "Saqlab bo'lmadi: {error}": "Не удалось сохранить: {error}",
  "Fayl tanlashda xato: {error}": "Ошибка выбора файла: {error}",
  "{name} tayyor — {size}": "{name} готов — {size}",
  "{name} bekor qilindi": "{name}: отменено",
  "{name}: natija asldan katta ({size}). CRF'ni oshiring yoki CPU'ni tanlang.": "{name}: результат больше оригинала ({size}). Увеличьте CRF или выберите CPU.",
  "Tekshirib bo'lmadi: {error}": "Не удалось проверить: {error}",
  "Yangilashda xato: {error}": "Ошибка обновления: {error}",
  "Joriy ish tugagach yangilash mumkin": "Обновить можно после завершения текущей задачи",
  "Saqlash joyini tanlashda xato: {error}": "Ошибка выбора места сохранения: {error}",
  "ffmpeg {version} tayyor": "ffmpeg {version} готов",
  "ffmpeg tayyor": "ffmpeg готов",
  "ffmpeg topilmadi": "ffmpeg не найден",
  "ffmpeg topilmadi. macOS: brew install ffmpeg": "ffmpeg не найден. macOS: brew install ffmpeg",
  "Bu ilova Tauri ichida ishlashi kerak. Terminalda": "Это приложение работает только внутри Tauri. Выполните в терминале",
  "buyrug'ini ishlating.": ".",
};

/* Rust tomonidan keladigan xabarlar (core/src/lib.rs, src-tauri/src/main.rs). */
const RU_ERRORS = [
  [" topilmadi. Ilova bilan birga kelgan `binaries/` papkasi yo'q yoki ffmpeg o'rnatilmagan.",
    " не найден. Нет папки `binaries/` из комплекта приложения и ffmpeg не установлен."],
  ["Faylni o'qib bo'lmadi", "Не удалось прочитать файл"],
  ["Javobni tahlil qilib bo'lmadi", "Не удалось разобрать ответ"],
  ["Video oqimi topilmadi", "Видеопоток не найден"],
  ["Kirish fayli ko'rsatilmagan", "Не указан входной файл"],
  ["Chiqish fayli ko'rsatilmagan", "Не указан выходной файл"],
  ["Natija faylini saqlab bo'lmadi", "Не удалось сохранить файл результата"],
  ["Chiqish fayli kirish fayli bilan bir xil", "Выходной файл совпадает с входным"],
  ["Fayl yo'li to'liq bo'lishi kerak", "Нужен полный путь к файлу"],
  ["Fayl topilmadi", "Файл не найден"],
  ["Papka yaratilmadi", "Не удалось создать папку"],
  ["Bu videoda ovoz yo'q", "В этом видео нет звука"],
  ["ffprobe ishga tushmadi", "Не удалось запустить ffprobe"],
  ["ffmpeg ishga tushmadi", "Не удалось запустить ffmpeg"],
  ["Jarayonni kutishda xato", "Ошибка ожидания процесса"],
  ["ffmpeg xatosi (kod", "ошибка ffmpeg (код"],
  ["Yangilanish topilmadi", "Обновление не найдено"],
  ["Bo'lak hajmi juda kichik: kalit kadrlar oralig'i unga sig'maydi", "Слишком маленький размер части: интервал ключевых кадров в него не помещается"],
  ["Bo'laklarga bo'lib bo'lmadi (to'liq fayl saqlandi)", "Не удалось разделить на части (полный файл сохранён)"],
  ["Birlashtirish uchun kamida ikkita video kerak", "Для объединения нужно минимум два видео"],
  ["Videolar formati har xil", "Форматы видео различаются"],
  ["video kodeki", "видеокодек"],
  ["o'lchami", "размер кадра"],
  ["ovoz formati", "формат звука"],
  ["Avval hammasini bir xil sozlama bilan siqing.", "Сначала сожмите все с одинаковыми настройками."],
  ["Fayl nomida yangi qator belgisi bor", "В имени файла есть перевод строки"],
  ["noma'lum xato", "неизвестная ошибка"],
];

const LANGUAGES = { uz: null, ru: RU };

let lang = (() => {
  const saved = localStorage.getItem(LANG_KEY);
  if (saved in LANGUAGES) return saved;
  return String(navigator.language).toLowerCase().startsWith("ru") ? "ru" : "uz";
})();

function t(source, vars = {}) {
  const text = (LANGUAGES[lang] && LANGUAGES[lang][source]) || source;
  return text.replace(/\{(\w+)\}/g, (all, key) => (key in vars ? String(vars[key]) : all));
}

function tError(error) {
  const text = String(error);
  if (lang !== "ru") return text;
  return RU_ERRORS.reduce((out, [uz, ru]) => out.replace(uz, ru), text);
}

/* index.html'dagi statik matn va atributlar bir marta yig'iladi. JS keyin
   qayta yozgan elementlarda eski tugun uzilib qoladi — ularni render o'zi tarjima qiladi. */
const staticTexts = (() => {
  const found = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const raw = node.nodeValue;
    const source = raw.trim().replace(/\s+/g, " ");
    if (!(source in RU)) continue;
    const [before] = raw.match(/^\s*/);
    const [after] = raw.match(/\s*$/);
    found.push((value) => { node.nodeValue = before + value + after; });
    found[found.length - 1].source = source;
  }
  for (const attr of ["title", "placeholder", "aria-label"]) {
    for (const el of document.querySelectorAll(`[${attr}]`)) {
      const source = el.getAttribute(attr);
      if (!(source in RU)) continue;
      const apply = (value) => el.setAttribute(attr, value);
      apply.source = source;
      found.push(apply);
    }
  }
  return found;
})();

function applyStaticTexts() {
  document.documentElement.lang = lang;
  for (const apply of staticTexts) apply(t(apply.source));
}

function setLanguage(next) {
  if (!(next in LANGUAGES)) return;
  lang = next;
  localStorage.setItem(LANG_KEY, next);
  applyStaticTexts();
}
