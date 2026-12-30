//! The interface's languages, the same twenty-eight as openOMSI's. A text is written in English
//! where it is used, `tr("Save")`, and its translations are in `locales/<language>.po`, found by
//! that English (docs/TRANSLATING.md). Where one English word needs two translations the place
//! says which it means: `trc("a bus stop", "Stop")`. A text without a translation is shown in
//! English. The build packs the files (build.rs); only the language in use is unpacked.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::OnceLock;

static LANG: AtomicU8 = AtomicU8::new(0);
/// False while the language's script has no font on this system (its texts stay English).
static DRAWABLE: AtomicBool = AtomicBool::new(true);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Lang {
    En,
    Ru,
    De,
    Fr,
    Uk,
    Be,
    Kk,
    Pl,
    Cs,
    Hu,
    Es,
    Ca,
    Pt,
    PtPt,
    It,
    Nl,
    Sv,
    Tr,
    Ja,
    ZhTw,
    Ko,
    Th,
    Vi,
    Id,
    Ms,
    Tl,
    Zh,
    Hi,
}

/// A language: its code (openOMSI's interface tables use the same), its name in itself, the
/// map description's code (`global_<code>.dsc`) and other spellings a settings file or the
/// system's locale may use.
pub struct Language {
    pub lang: Lang,
    pub code: &'static str,
    pub name: &'static str,
    pub aliases: &'static [&'static str],
}

macro_rules! lang {
    ($l:ident, $code:literal, $name:literal, [$($a:literal),*]) => {
        Language { lang: Lang::$l, code: $code, name: $name, aliases: &[$($a),*] }
    };
}

/// Every language, in openOMSI's order.
pub const LANGUAGES: &[Language] = &[
    lang!(En, "en", "English", ["english"]),
    lang!(De, "de", "Deutsch", ["ger", "german", "deutsch"]),
    lang!(Fr, "fr", "Français", ["fre", "french", "francais", "français"]),
    lang!(Ru, "ru", "Русский", ["russian", "русский"]),
    lang!(Uk, "uk", "Українська", ["ua", "ukrainian", "українська"]),
    lang!(Be, "be", "Беларуская", ["by", "belarusian", "беларуская"]),
    lang!(Kk, "kk", "Қазақша", ["kz", "kazakh", "қазақша"]),
    lang!(Pl, "pl", "Polski", ["polish", "polski"]),
    lang!(Cs, "cs", "Čeština", ["cz", "czech", "čeština", "ces"]),
    lang!(Hu, "hu", "Magyar", ["hungarian", "magyar"]),
    lang!(Es, "es", "Español", ["spa", "spanish", "español"]),
    lang!(Ca, "ca", "Català", ["cat", "ca-es", "ca-ad", "catalan", "català", "catala"]),
    lang!(Pt, "pt", "Português (Brasil)", ["br", "pt-br", "por", "portuguese", "português"]),
    lang!(PtPt, "pt-pt", "Português (Portugal)", ["pt-portugal", "portuguese-portugal", "português (portugal)", "português de portugal"]),
    lang!(It, "it", "Italiano", ["italian", "italiano"]),
    lang!(Nl, "nl", "Nederlands", ["dutch", "nederlands"]),
    lang!(Sv, "sv", "Svenska", ["se", "sv-se", "sv-fi", "swedish", "svenska"]),
    lang!(Tr, "tr", "Türkçe", ["turkish", "türkçe"]),
    lang!(Ja, "ja", "日本語", ["jp", "japanese", "日本語"]),
    lang!(ZhTw, "zh-tw", "繁體中文", ["zh-hant", "zh-hk", "zh-mo", "cht", "traditional chinese", "繁體中文", "繁体中文"]),
    lang!(Ko, "ko", "한국어", ["kr", "korean", "한국어"]),
    lang!(Th, "th", "ไทย", ["thai", "ไทย"]),
    lang!(Vi, "vi", "Tiếng Việt", ["vietnamese", "tiếng việt"]),
    lang!(Id, "id", "Bahasa Indonesia", ["indonesian", "bahasa indonesia"]),
    lang!(Ms, "ms", "Bahasa Melayu", ["malay", "bahasa melayu"]),
    lang!(Tl, "tl", "Filipino", ["fil", "filipino", "tagalog"]),
    lang!(Zh, "zh", "中文 (简体)", ["zh-cn", "zh-sg", "zh-hans", "zhs", "chs", "cn", "chinese", "simplified chinese", "简体中文", "簡體中文", "中文"]),
    lang!(Hi, "hi", "हिन्दी", ["hindi", "हिन्दी"]),
];

/// Every text is translated into these; the menus name them first.
pub const STANDARD: [Lang; 3] = [Lang::Pt, Lang::En, Lang::Ru];

/// The languages in the menus' order: the standard ones, then the others.
pub fn listed() -> impl Iterator<Item = &'static Language> {
    STANDARD.iter().map(|l| l.info()).chain(LANGUAGES.iter().filter(|l| !STANDARD.contains(&l.lang)))
}

// (`PACKED`: every file of `locales/` by its name without the ending, packed)
include!(concat!(env!("OUT_DIR"), "/locales.rs"));

/// (context, English) -> the translation; most texts have no context.
type Table = HashMap<(&'static str, &'static str), &'static str, std::hash::BuildHasherDefault<crate::library::Fx>>;

impl Lang {
    fn from_index(i: u8) -> Lang {
        LANGUAGES.iter().map(|l| l.lang).chain([Lang::Ru]).find(|l| *l as u8 == i).unwrap_or(Lang::En)
    }

    pub fn info(self) -> &'static Language {
        LANGUAGES.iter().find(|l| l.lang == self).unwrap_or(&LANGUAGES[0])
    }
}

pub fn set(lang: Lang) {
    LANG.store(lang as u8, Ordering::Relaxed);
}

pub fn set_drawable(ok: bool) {
    DRAWABLE.store(ok, Ordering::Relaxed);
}

pub fn get() -> Lang {
    Lang::from_index(LANG.load(Ordering::Relaxed))
}

pub fn code(l: Lang) -> &'static str {
    l.info().code
}

/// The language a settings value names, else the system's.
pub fn from_code(c: &str) -> Lang {
    if let Some(l) = by_name(c) {
        return l;
    }
    system().unwrap_or(Lang::En)
}

/// The language a code or another spelling of one names (`pt_BR`, `zh-Hant`, `Deutsch`).
pub fn by_name(c: &str) -> Option<Lang> {
    let s = c.trim().to_lowercase().replace('_', "-");
    // (`de-DE.UTF-8`, `ru@euro`: the encoding and the modifier are not the language)
    let s = s.split(['.', '@']).next().unwrap_or("").to_string();
    if s.is_empty() {
        return None;
    }
    let exact = |s: &str| LANGUAGES.iter().find(|l| l.code == s || l.aliases.contains(&s)).map(|l| l.lang);
    if let Some(l) = exact(&s) {
        return Some(l);
    }
    // Chinese by its script or its country: Taiwan, Hong Kong and Macau write the traditional one
    let mut parts = s.split('-');
    let first = parts.next().unwrap_or("");
    if first == "zh" {
        return Some(if s.contains("hant") || s.ends_with("-tw") || s.ends_with("-hk") || s.ends_with("-mo") { Lang::ZhTw } else { Lang::Zh });
    }
    exact(first)
}

/// The system's language from its locale variables, else the platform's own setting.
fn system() -> Option<Lang> {
    for v in ["LC_ALL", "LC_MESSAGES", "LANGUAGE", "LANG"] {
        if let Some(l) = std::env::var(v).ok().filter(|v| !v.is_empty() && v != "C" && v != "POSIX").and_then(|v| v.split(':').find_map(by_name)) {
            return Some(l);
        }
    }
    platform_locales().into_iter().find_map(|l| by_name(&l))
}

#[cfg(target_os = "macos")]
fn platform_locales() -> Vec<String> {
    // (`("zh-Hant-TW", "en-US")`: the user's languages, the first they chose first)
    let out = std::process::Command::new("defaults").args(["read", "-g", "AppleLanguages"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    out.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).filter(|w| w.len() >= 2).map(str::to_string).collect()
}

#[cfg(windows)]
fn platform_locales() -> Vec<String> {
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32;
    }
    let mut buf = [0u16; 85];
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if n > 1 { vec![String::from_utf16_lossy(&buf[..n as usize - 1])] } else { Vec::new() }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn platform_locales() -> Vec<String> {
    Vec::new()
}

/// The name of a language's file in `locales/`, as gettext's tools name them.
fn file(l: Lang) -> &'static str {
    match l {
        Lang::Pt => "pt_BR",
        Lang::PtPt => "pt_PT",
        Lang::Zh => "zh_CN",
        Lang::ZhTw => "zh_HK",
        Lang::Tl => "fil",
        l => code(l),
    }
}

/// The packed texts of a language: context, English and translation, each ended by a zero.
fn packed(name: &str) -> Table {
    let Some((_, bytes)) = PACKED.iter().find(|(n, _)| *n == name) else { return Table::default() };
    let mut text = String::new();
    if std::io::Read::read_to_string(&mut flate2::read::DeflateDecoder::new(*bytes), &mut text).is_err() {
        return Table::default();
    }
    let text: &'static str = Box::leak(text.into_boxed_str());
    let mut parts = text.split('\0');
    let mut out = Table::default();
    while let (Some(ctx), Some(en), Some(t)) = (parts.next(), parts.next(), parts.next()) {
        out.insert((ctx, en), t);
    }
    out
}

/// A translator's own copy, `TRAMO_LOCALES=<folder>`: read over the program's when it starts,
/// so a translation is seen without building the program.
fn on_disk(name: &str, into: &mut Table) {
    let Some(dir) = std::env::var_os("TRAMO_LOCALES").filter(|d| !d.is_empty()) else { return };
    let path = std::path::Path::new(&dir).join(format!("{name}.po"));
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    match crate::po::parse(&text) {
        Ok(entries) => {
            for e in entries.into_iter().filter(|e| e.usable()) {
                into.insert((e.context.leak(), e.english.leak()), e.text.leak());
            }
        }
        Err(e) => log::warn!("{}: {e}", path.display()),
    }
}

fn table(l: Lang) -> &'static Table {
    static TABLES: [OnceLock<Table>; 28] = [const { OnceLock::new() }; 28];
    TABLES[l as usize].get_or_init(|| {
        let mut t = packed(file(l));
        on_disk(file(l), &mut t);
        t
    })
}

/// The text in the current language.
pub fn tr(en: &'static str) -> &'static str {
    trc("", en)
}

/// The text in the current language, where the English alone does not say what is meant:
/// the context tells the translators, and is never shown.
pub fn trc(context: &'static str, en: &'static str) -> &'static str {
    in_lang(get(), context, en)
}

/// The text in a named language, whichever is chosen (the command search knows every
/// standard language's names).
pub fn tr_in(l: Lang, en: &'static str) -> &'static str {
    in_lang(l, "", en)
}

fn in_lang(l: Lang, context: &'static str, en: &'static str) -> &'static str {
    if l == Lang::En || (l != Lang::Ru && !DRAWABLE.load(Ordering::Relaxed)) {
        return en;
    }
    let t = table(l);
    t.get(&(context, en)).or_else(|| t.get(&("", en))).copied().unwrap_or(en)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_are_found_by_every_spelling() {
        assert_eq!(by_name("ru_RU.UTF-8"), Some(Lang::Ru));
        assert_eq!(by_name("pt_BR"), Some(Lang::Pt));
        assert_eq!(by_name("pt-PT"), Some(Lang::PtPt));
        assert_eq!(by_name("zh-Hant-TW"), Some(Lang::ZhTw));
        assert_eq!(by_name("zh_CN"), Some(Lang::Zh));
        assert_eq!(by_name("fil"), Some(Lang::Tl));
        assert_eq!(by_name("de-AT"), Some(Lang::De));
        assert_eq!(by_name("xx"), None);
        assert_eq!(by_name(""), None);
    }

    #[test]
    fn every_language_has_its_place() {
        for (i, l) in LANGUAGES.iter().enumerate() {
            assert_eq!(Lang::from_index(l.lang as u8), l.lang, "{}", l.code);
            assert_eq!(by_name(l.code), Some(l.lang), "{}", l.code);
            let _ = i;
        }
        assert_eq!(LANGUAGES.len(), 28);
    }

    #[test]
    fn every_language_has_its_table() {
        for l in LANGUAGES.iter().filter(|l| l.lang != Lang::En) {
            let t = table(l.lang);
            assert!(t.len() > 2000, "{}: {} texts", l.code, t.len());
            assert!(t.get(&("", "Save")).is_some_and(|s| *s != "Save"), "{} has no word for Save", l.code);
        }
    }

    #[test]
    fn the_standard_languages_have_every_text() {
        let all = crate::po::parse(include_str!("../locales/tramo.pot")).unwrap();
        assert!(all.len() > 5000);
        for l in STANDARD.into_iter().filter(|l| *l != Lang::En) {
            let t = table(l);
            for e in &all {
                assert!(t.contains_key(&(e.context.as_str(), e.english.as_str())), "{l:?}: {:?} {:?}", e.context, e.english);
            }
        }
        assert_eq!(listed().count(), LANGUAGES.len());
        assert_eq!(listed().next().map(|l| l.code), Some("pt"));
    }

    #[test]
    fn a_context_picks_the_meaning() {
        let t = table(Lang::Pt);
        assert_eq!(t[&("", "Copy")], "Copiar");
        assert_eq!(t[&("noun", "Copy")], "Cópia");
    }

    /// The Hong Kong table speaks of the roads as Hong Kong does: traffic lights are
    /// red-green lights, a phase is a change of lights, a lane is a traffic line, and a
    /// spline is a spline. A crossing's blocking is a give-way or mutual-exclusion rule, a
    /// save overwrites the file, and things are picked with 選取, never with 挑. (The words
    /// these replace are listed: a translation that brings one back is caught here.)
    #[test]
    fn the_hong_kong_table_uses_hong_kong_road_words() {
        let t = table(Lang::ZhTw);
        assert!(t.len() > 2000, "{} texts", t.len());
        let taiwan = ["車道", "拖曳", "相位", "時相", "樣條", "號誌燈", "公車", "既有", "封鎖", "挑", "人行道", "方向燈", "坡度", "寬度", "轉燈階段", "保持路口淨空"];
        for ((_, en), tr) in t.iter() {
            for w in taiwan {
                // (行車道 is the roadway as a whole - a carriageway - and Hong Kong's own word;
                // 車道 alone, a lane, is not)
                let hay = tr.replace("行車道", "");
                assert!(!hay.contains(w), "{en:?} says {tr:?}: {w} is not Hong Kong's word");
            }
        }
        assert_eq!(t.get(&("", "Fit")).copied(), Some("置中縮放"));
        assert_eq!(t.get(&("", "Traffic light")).copied(), Some("紅綠燈"));
        assert_eq!(t.get(&("", "Phase")).copied(), Some("燈號階段"));
        assert_eq!(t.get(&("", "Lanes")).copied(), Some("行車線"));
        assert_eq!(t.get(&("", "Blocks")).copied(), Some("路徑互斥"));
        assert_eq!(t.get(&("", "Turn signal")).copied(), Some("指揮燈"));
        assert_eq!(t.get(&("", "Width")).copied(), Some("闊度"));
        assert_eq!(t.get(&("", "Slope")).copied(), Some("斜度"));
        assert_eq!(t.get(&("", "Footway")).copied(), Some("行人路"));
        assert_eq!(t.get(&("", "Request loops")).copied(), Some("車輛感應線圈"));
        assert!(t.get(&("", "Pick a crossing object of the map")).is_some_and(|s| s.contains("選取")), "{:?}", t.get(&("", "Pick a crossing object of the map")));
        // (the railway's signals keep their own word: they are not traffic lights)
        assert!(t.get(&("", "Signal routes")).is_some_and(|s| s.contains("號誌")), "{:?}", t.get(&("", "Signal routes")));
    }

    #[test]
    fn a_text_without_a_translation_is_shown_in_english() {
        set(Lang::De);
        let translate = tr;
        assert_eq!(translate("A text no table has"), "A text no table has");
        set(Lang::En);
    }
}
