//! What an object is, read from its name: file, friendly name and folders, in the languages
//! OMSI's scenery is named in. Whole words, not bits of text ("cartaz" is no car, "Baumarkt" no
//! tree), the file's own name before its folder's (a bench in a folder of lamps is a bench).

/// The languages words are listed in; what a model is named in says where it is at home.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Lang {
    De,
    En,
    /// Portuguese and Spanish.
    Ibero,
    /// French and Italian.
    Latin,
    /// Polish, Czech, Slovak, Croatian.
    Slav,
    Ru,
}

impl Lang {
    /// The same for a place on a map.
    pub fn at(g: &crate::geo::Georef, p: glam::DVec2) -> &'static [Lang] {
        let (lat, lon) = g.lat_lon(p);
        Lang::of(tramo_roadnet::Region::at(lat, lon))
    }

    /// The language scenery of a region is named in, first the likeliest.
    pub fn of(r: tramo_roadnet::Region) -> &'static [Lang] {
        use tramo_roadnet::Region as R;
        match r {
            R::LatinAmerica => &[Lang::Ibero],
            R::SouthernEurope => &[Lang::Ibero, Lang::Latin],
            R::CentralEurope => &[Lang::De, Lang::Slav],
            R::PostSoviet => &[Lang::Ru, Lang::Slav],
            R::British | R::NorthAmerica => &[Lang::En],
            _ => &[],
        }
    }
}

/// Words by language. A word as it is matches a whole word and its plural; `*word` the end of
/// one too (German's "strassenlaterne"), `word*` its beginning ("скамейка"); words apart by a
/// space those words in a row, written together or not.
pub type Words = &'static [(Lang, &'static [&'static str])];

/// A name in words: lower case, no accents, cut at spaces, signs, digits and capitals.
pub fn words(name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut now = String::new();
    let mut lower = false;
    for c in name.chars() {
        // (a bracket, a digit or a sign ends a word; so does a capital after a small letter)
        if !c.is_alphabetic() && !('\u{300}'..='\u{36f}').contains(&c) {
            if !now.is_empty() {
                out.push(std::mem::take(&mut now));
            }
            lower = false;
            continue;
        }
        if c.is_uppercase() && lower && !now.is_empty() {
            out.push(std::mem::take(&mut now));
        }
        lower = c.is_lowercase();
        now.push(c);
    }
    if !now.is_empty() {
        out.push(now);
    }
    out.iter().map(|w| crate::i18n::plain(w)).filter(|w| !w.is_empty()).collect()
}

fn plural(word: &str, of: &str) -> bool {
    word.strip_prefix(of).is_some_and(|end| matches!(end, "" | "s" | "es" | "e" | "n" | "en" | "er" | "ne" | "i" | "y"))
}

/// The place in `name` where `w` is found: its first word and the one past its last.
fn found(name: &[String], w: &str) -> Option<(usize, usize)> {
    let one = |i: usize| (i, i + 1);
    if let Some(end) = w.strip_prefix('*') {
        return name.iter().position(|n| plural(n, end) || ["", "s", "e", "n", "en", "es"].iter().any(|p| n.len() > end.len() && n.ends_with(&format!("{end}{p}")))).map(one);
    }
    let parts: Vec<&str> = w.split(' ').collect();
    // (a word, or its beginning when it is written "word*")
    let is = |n: &str, p: &str| p.strip_suffix('*').map_or_else(|| plural(n, p), |start| n.starts_with(start));
    let whole = parts.concat();
    if let Some(i) = name.iter().position(|n| is(n, &whole)) {
        return Some(one(i));
    }
    let k = parts.len();
    if k == 1 {
        return None;
    }
    (0..(name.len() + 1).saturating_sub(k)).find(|&i| (0..k).all(|j| is(&name[i + j], parts[j]))).map(|i| (i, i + k))
}

/// The first of `list` in a name: its language, and whether it is what the name is about. A
/// German or English name is about its last word (a "lamp post box" is a box), a Portuguese or
/// French one about its first (a "placa casa" is a sign); a single letter counts for nothing.
pub fn find(name: &[String], list: Words) -> Option<(Lang, bool)> {
    let mut best: Option<(Lang, bool)> = None;
    let small = |w: &[String]| w.iter().all(|w| w.chars().count() < 2);
    for (lang, ws) in list {
        for w in *ws {
            if let Some((a, b)) = found(name, w) {
                let head = if matches!(lang, Lang::Ibero | Lang::Latin) { small(&name[..a]) } else { small(&name[b..]) };
                if best.is_none_or(|b| head && !b.1) {
                    best = Some((*lang, head));
                }
            }
        }
    }
    best
}

pub fn any(name: &[String], list: Words) -> bool {
    find(name, list).is_some()
}

/// An object's names: its file's and friendly name's words, and its folders'.
pub struct Name {
    pub file: Vec<String>,
    pub friendly: Vec<String>,
    pub folders: Vec<String>,
}

impl Name {
    pub fn of(rel: &str, friendly: &str) -> Name {
        let mut parts: Vec<&str> = rel.split(['\\', '/']).collect();
        let file = parts.pop().unwrap_or_default();
        let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
        // (the root folder's own name says nothing)
        let folders = parts.iter().skip(1).flat_map(|p| words(p)).collect();
        Name { file: words(stem), friendly: words(friendly), folders }
    }

    /// How surely it is one of `list` (0: not at all), and in what language it says so.
    pub fn score(&self, list: Words) -> (i32, Option<Lang>) {
        let (file, friendly, folders) = (find(&self.file, list), find(&self.friendly, list), find(&self.folders, list));
        let mut s = 0;
        s += file.map_or(0, |f| if f.1 { 12 } else { 10 });
        s += friendly.map_or(0, |f| if file.is_some() { 1 } else if f.1 { 11 } else { 9 });
        s += folders.map_or(0, |_| if file.is_some() || friendly.is_some() { 2 } else { 4 });
        (s, file.or(friendly).or(folders).map(|f| f.0))
    }

    /// Words that make a model a poor choice for a clean new map: a copy, a broken or snowed-in one.
    pub fn second_rate(&self) -> bool {
        const POOR: Words = &[
            (Lang::De, &["kopie", "kaputt", "defekt", "schnee", "winter", "umgefallen", "beschmiert", "nacht", "unfall"]),
            (Lang::En, &["copy", "broken", "damaged", "snow", "winter", "test", "old", "backup", "night", "graffiti", "invisible", "dummy"]),
            (Lang::Ibero, &["copia", "quebrado", "quebrada", "destruido", "neve", "teste", "velho", "velha", "invisivel"]),
            (Lang::Ru, &["копия", "сломан*", "снег*", "зим*", "тест"]),
        ];
        any(&self.file, POOR)
    }
}

use Lang::*;

/// Words that make an object a building.
pub const BUILDING: Words = &[
    (De, &["*haus", "*hauser", "*haeuser", "*gebaude", "*gebaeude", "wohn*", "*block", "*laden", "*geschaft", "*buro", "*buero", "*fabrik", "*halle", "*garage", "*kirche", "*schule", "*bahnhof", "*scheune", "*lager", "*hof", "villa", "altbau", "neubau", "plattenbau", "*amt", "*markt", "*klinik", "*tankstelle", "*werk"]),
    (En, &["*house", "*building", "build", "block", "home", "flat", "apartment", "shop", "store", "office", "factory", "hall", "church", "school", "station", "hotel", "warehouse", "barn", "farm", "tower", "skyscraper", "hospital", "bank", "market", "supermarket", "restaurant", "garage", "cottage", "terrace"]),
    (Ibero, &["casa", "casinha", "casarao", "sobrado", "predio", "edificio", "edificacao", "loja", "lojinha", "comercio", "igreja", "capela", "escola", "colegio", "creche", "fabrica", "galpao", "mercado", "supermercado", "mercadinho", "padaria", "farmacia", "drogaria", "posto", "banco", "hospital", "clinica", "hotel", "shopping", "apartamento", "residencia", "residencial", "condominio", "barraco", "favela", "bar", "lanchonete", "restaurante", "pizzaria", "oficina", "borracharia", "rodoviaria", "delegacia", "prefeitura", "torre", "garagem", "edificios", "iglesia", "escuela", "tienda", "panaderia", "almacen", "nave industrial"]),
    (Latin, &["maison", "immeuble", "batiment", "magasin", "eglise", "ecole", "usine", "gare", "mairie", "palazzo", "chiesa", "scuola", "negozio", "fabbrica", "casetta", "condominio", "capannone"]),
    (Slav, &["dom", "domek", "budynek", "blok", "sklep", "kosciol", "szkola", "fabryka", "hala", "kamienica", "budova", "dum", "obchod", "kostel", "skola", "tovarna", "nadrazi", "kuca", "zgrada", "panelak", "bytovka"]),
    (Ru, &["дом*", "здан*", "магаз*", "школ*", "церк*", "завод*", "склад*", "вокзал*", "больниц*", "хрущ*", "брежн*", "панель*", "гараж*", "khrush*", "hrush*", "brezh*", "zdan*", "panelka"]),
];

/// ...and that make one no building whatever else its name says.
pub const NOT_BUILDING: Words = &[
    (De, &["*baum", "*haltestelle", "*schild", "*laterne", "*lampe", "*leuchte", "*zaun", "*auto", "*ampel", "*mast", "hausnummer", "*poller", "*briefkasten", "*mauer", "*fenster", "*tur", "*dach", "*sitzbank", "*parkbank", "*werbetafel", "*kreuzung", "*brucke", "*mulltonne", "*muelltonne"]),
    (En, &["tree", "bus stop", "busstop", "sign", "lamp", "fence", "car", "bench", "light", "pole", "mast", "wall", "window", "door", "roof", "gate", "bridge", "house number", "driveway", "billboard", "crossing", "junction"]),
    (Ibero, &["arvore", "ponto", "parada", "placa", "poste", "cerca", "muro", "carro", "semaforo", "banco praca", "banco de praca", "janela", "porta", "portao", "telhado", "ponte", "lixeira", "caixa correio", "orelhao", "outdoor", "cruzamento", "calcada", "arbol", "farola", "letrero", "valla", "puente"]),
    (Latin, &["arbre", "panneau", "lampadaire", "cloture", "voiture", "mur", "pont", "albero", "cartello", "lampione", "recinzione", "muro", "ponte"]),
    (Slav, &["drzewo", "przystanek", "znak", "latarnia", "plot", "ogrodzenie", "mur", "strom", "zastavka", "lampa", "zed", "most"]),
    (Ru, &["дерев*", "останов*", "знак*", "фонар*", "забор*", "столб*", "окн*", "крыш*", "мост*", "светофор*"]),
];

/// Words that make a mesh a tree or a bush.
pub const PLANT: Words = &[
    (De, &["*baum", "*baume", "*baeume", "*busch", "*busche", "*strauch", "*hecke", "eiche", "birke", "buche", "linde", "ahorn", "kastanie", "platane", "pappel", "weide", "*tanne", "*kiefer", "*fichte", "larche", "laerche"]),
    (En, &["tree", "plant", "bush", "shrub", "hedge", "oak", "birch", "beech", "maple", "chestnut", "poplar", "willow", "palm", "fir", "pine", "spruce", "larch", "cypress", "conifer", "cedar"]),
    (Ibero, &["arvore", "arvorezinha", "vegetacao", "vegetacoes", "planta", "arbusto", "moita", "palmeira", "coqueiro", "bananeira", "mangueira", "ipe", "jacaranda", "flamboyant", "sibipiruna", "eucalipto", "pinheiro", "araucaria", "bambu", "arbol", "palmera", "pino"]),
    (Latin, &["arbre", "arbuste", "buisson", "haie", "sapin", "chene", "platane", "peuplier", "albero", "cespuglio", "siepe", "abete", "quercia"]),
    (Slav, &["drzewo", "drzewa", "krzak", "zywoplot", "brzoza", "sosna", "swierk", "topola", "strom", "stromy", "ker", "briza", "smrk", "drvo", "grm"]),
    (Ru, &["дерев*", "куст*", "берез*", "дуб", "тополь*", "клен*", "ель", "елк*", "сосн*", "каштан*", "лип*"]),
];

pub const CONIFER: Words = &[
    (De, &["*tanne", "*kiefer", "*fichte", "larche", "laerche", "*nadelbaum"]),
    (En, &["fir", "pine", "spruce", "conifer", "larch", "cedar", "cypress", "pinus", "picea", "abies"]),
    (Ibero, &["pinheiro", "araucaria", "cipreste", "pino"]),
    (Latin, &["sapin", "pin", "abete"]),
    (Slav, &["sosna", "swierk", "smrk", "borovice"]),
    (Ru, &["ель", "елк*", "сосн*"]),
];

pub const BUSH: Words = &[
    (De, &["*busch", "*busche", "*strauch", "*hecke"]),
    (En, &["bush", "shrub", "hedge"]),
    (Ibero, &["arbusto", "moita", "cerca viva", "seto"]),
    (Latin, &["arbuste", "buisson", "haie", "cespuglio", "siepe"]),
    (Slav, &["krzak", "zywoplot", "ker", "grm"]),
    (Ru, &["куст*"]),
];

/// Splines: fences, and walls.
pub const FENCE: Words = &[
    (De, &["*zaun", "*zaune", "*gitter", "*gelander"]),
    (En, &["fence", "railing"]),
    (Ibero, &["cerca", "grade", "alambrado", "gradil", "valla", "reja"]),
    (Latin, &["cloture", "grillage", "recinzione"]),
    (Slav, &["ogrodzenie", "plot", "ograda"]),
    (Ru, &["забор*", "огражд*"]),
];
pub const WALL: Words = &[
    (De, &["*mauer"]),
    (En, &["wall"]),
    (Ibero, &["muro", "mureta", "tapia", "pared"]),
    (Latin, &["mur", "muret", "muro"]),
    (Slav, &["mur", "zed", "zid"]),
    (Ru, &["стен*"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_in_words() {
        assert_eq!(words("1A_CASA 11"), ["a", "casa"]);
        assert_eq!(words("{{VEGETAÇÕES}}"), ["vegetacoes"]);
        assert_eq!(words("StreetLamp02big"), ["street", "lamp", "big"]);
        assert_eq!(words("str_2spur_8m_mão única"), ["str", "spur", "m", "mao", "unica"]);
    }

    #[test]
    fn whole_words_their_plurals_and_compounds() {
        let is = |n: &str, w: Words| any(&words(n), w);
        assert!(is("NBS_Casas Comuns", BUILDING) && is("Mehrfamilienhaus", BUILDING) && is("жилой_дом_5", BUILDING));
        assert!(!is("cascata", BUILDING) && !is("household_items", BUILDING));
        assert!(is("___ARVORES___", PLANT) && is("Laubbäume", PLANT) && !is("Baumarkt", PLANT) && !is("arborist", PLANT));
        assert!(is("Muro Tijolo", WALL) && !is("murmur", WALL));
        // two words apart or as one
        const BIN: Words = &[(Lang::En, &["waste bin"])];
        assert_eq!(find(&words("placa casa 2"), BUILDING).map(|f| f.1), Some(false));
        assert_eq!(find(&words("1A_CASA 11 azul"), BUILDING).map(|f| f.1), Some(true));
        assert!(is("waste_bin_2", BIN) && is("WasteBin", BIN) && is("wastebins", BIN) && !is("bin waste", BIN));
    }

    #[test]
    fn the_files_own_name_says_more_than_its_folder() {
        let in_folder = Name::of("Sceneryobjects\\Casas\\objeto1.sco", "").score(BUILDING).0;
        let by_name = Name::of("Sceneryobjects\\Coisas\\casa1.sco", "").score(BUILDING);
        let friendly = Name::of("Sceneryobjects\\X\\o1.sco", "Casa azul").score(BUILDING).0;
        assert!(in_folder > 0 && friendly > in_folder && by_name.0 > friendly);
        assert_eq!(by_name.1, Some(Lang::Ibero));
        assert_eq!(Name::of("Sceneryobjects\\X\\o1.sco", "o1").score(BUILDING), (0, None));
        assert!(Name::of("Sceneryobjects\\Generic\\bus_stop - Copia.sco", "").second_rate());
    }
}
