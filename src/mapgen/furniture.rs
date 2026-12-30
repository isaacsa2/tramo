//! Street furniture and street trees: what a street has besides its roadway. The road
//! network designer places them on the designed streets (`tramo_roadnet::props`): lamps
//! on the sidewalk just behind the kerb facing the road, trees in the verges, OSM's benches,
//! bins, hydrants, bollards and post boxes snapped off the roadway and turned to their street.
//! Here they are given models; fences and walls are cut off the roadways.

use glam::DVec2;
use tramo_roadnet as rn;

use super::buildings::{chance, inside};
use super::catalogue::Catalogue;
use super::green::{Keep, TreePlan};
use super::names::{Lang::*, Words};
use super::roads::RoadPlan;
use super::{Evidence, Options};

/// A kind of street furniture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Prop {
    Lamp,
    Bench,
    Bin,
    Hydrant,
    Bollard,
    PostBox,
    BikeRack,
    PicnicTable,
    PhoneBox,
    AdPillar,
    AdBoard,
    Container,
    Planter,
    Cabinet,
    Vending,
    Statue,
    Flagpole,
    Charger,
    Clock,
    Shelter,
    Fountain,
    /// A place for a parked car (`[carpark_p]`): openOMSI puts the car there.
    Car,
}

impl Prop {
    pub const ALL: [Prop; 22] = [
        Prop::Lamp, Prop::Bench, Prop::Bin, Prop::Hydrant, Prop::Bollard, Prop::PostBox, Prop::BikeRack, Prop::PicnicTable, Prop::PhoneBox, Prop::AdPillar, Prop::AdBoard, Prop::Container, Prop::Planter, Prop::Cabinet, Prop::Vending, Prop::Statue, Prop::Flagpole, Prop::Charger, Prop::Clock, Prop::Shelter, Prop::Fountain, Prop::Car,
    ];

    /// Words in an object's names that make it one of these (a car park is known by what is in
    /// its file).
    pub fn words(self) -> Words {
        match self {
            Prop::Lamp => &[
                (De, &["*laterne", "*lampe", "*leuchte", "lichtmast", "*peitschenmast"]),
                (En, &["street light", "street lamp", "lamp", "lamp post", "lantern", "light pole"]),
                (Ibero, &["poste", "poste luz", "poste de luz", "luminaria", "iluminacao", "farola", "candeeiro", "lampada", "alumbrado"]),
                (Latin, &["lampadaire", "reverbere", "lampione", "candelabre"]),
                (Slav, &["latarnia", "latarnie", "lampa", "lampy", "osvetleni", "rasvjeta"]),
                (Ru, &["фонар*", "светильник*", "ламп*", "освещ*", "fonar*"]),
            ],
            Prop::Bench => &[(De, &["*sitzbank", "*parkbank", "sitzbanke", "parkbanke", "bank"]), (En, &["bench"]), (Ibero, &["banco praca", "banco de praca", "banco jardim", "banco parque", "banquinho", "banca praca"]), (Latin, &["banc", "panchina"]), (Slav, &["lawka", "lavicka", "lavice", "klupa"]), (Ru, &["скамей*", "скамья", "лавк*", "лавочк*"])],
            Prop::Bin => &[(De, &["*papierkorb", "*mulleimer", "*muelleimer", "abfalleimer", "*abfallkorb"]), (En, &["bin", "litter bin", "trash can", "trash bin", "waste basket", "garbage can", "dustbin"]), (Ibero, &["lixeira", "cesto lixo", "papelera", "lixo"]), (Latin, &["poubelle", "corbeille", "cestino"]), (Slav, &["kosz", "smietnik", "kos", "odpadkovy kos"]), (Ru, &["урна", "урны", "мусорк*"])],
            Prop::Hydrant => &[(De, &["*hydrant"]), (En, &["hydrant", "fire hydrant"]), (Ibero, &["hidrante"]), (Latin, &["bouche incendie", "idrante"]), (Slav, &["hydrant"]), (Ru, &["гидрант*"])],
            Prop::Bollard => &[(De, &["*poller", "absperrpfosten"]), (En, &["bollard"]), (Ibero, &["fradinho", "frade", "balizador", "bolardo"]), (Latin, &["borne", "potelet", "dissuasore"]), (Slav, &["slupek", "sloupek", "stupic"]), (Ru, &["столбик*"])],
            Prop::PostBox => &[(De, &["*briefkasten", "postkasten"]), (En, &["post box", "mailbox", "mail box", "letter box", "pillar box"]), (Ibero, &["caixa correio", "caixa de correio", "caixa correios", "buzon"]), (Latin, &["boite lettres", "boite aux lettres", "cassetta postale"]), (Slav, &["skrzynka pocztowa", "postovni schranka"]), (Ru, &["почтов* ящик", "почтовый"])],
            Prop::BikeRack => &[(De, &["*fahrradstander", "*fahrradstaender", "fahrradbugel", "fahrradbuegel"]), (En, &["bike rack", "bicycle rack", "bike stand", "bicycle stand", "cycle stand", "bicycle parking"]), (Ibero, &["bicicletario", "paraciclo", "aparcabicicletas"]), (Latin, &["arceau velo", "portabici"]), (Slav, &["stojak rowerowy", "stojan kola"]), (Ru, &["велопарк*", "велостоян*"])],
            Prop::PicnicTable => &[(De, &["picknicktisch"]), (En, &["picnic table", "picnic"]), (Ibero, &["mesa piquenique", "mesa praca", "mesa picnic"])],
            Prop::PhoneBox => &[(De, &["*telefonzelle", "telefonsaule"]), (En, &["phone box", "phone booth", "telephone booth", "telephone box", "payphone"]), (Ibero, &["orelhao", "cabine telefonica", "telefone publico", "cabina telefonica"]), (Latin, &["cabine telephonique", "cabina telefonica"]), (Slav, &["budka telefoniczna", "telefonni budka"]), (Ru, &["таксофон*"])],
            Prop::AdPillar => &[(De, &["*litfasssaule", "*litfasssaeule", "litfass", "*litfasaule"]), (En, &["advertising column", "ad pillar", "morris column", "poster column"]), (Latin, &["colonne morris"]), (Slav, &["slup ogloszeniowy"]), (Ru, &["афишн*"])],
            Prop::AdBoard => &[(De, &["*werbetafel", "*plakatwand", "*werbung", "plakat"]), (En, &["billboard", "advertisement", "ad board", "poster board"]), (Ibero, &["outdoor", "cartaz", "propaganda", "painel publicitario", "valla publicitaria"]), (Latin, &["panneau publicitaire", "cartellone"]), (Slav, &["reklama", "bilbord"]), (Ru, &["реклам*", "билборд*", "щит*"])],
            Prop::Container => &[(De, &["*altglas", "*glascontainer", "*altglascontainer", "*mulltonne", "*muelltonne", "mullcontainer", "muellcontainer"]), (En, &["dumpster", "wheelie bin", "recycling", "bottle bank", "garbage container", "waste container"]), (Ibero, &["cacamba", "container lixo", "contentor", "contenedor", "reciclagem", "ecoponto"]), (Latin, &["conteneur", "benne", "cassonetto"]), (Slav, &["kontener", "kontejner", "popelnice"]), (Ru, &["мусорн*", "контейнер*"])],
            Prop::Planter => &[(De, &["*blumenkubel", "*blumenkuebel", "*pflanzkubel", "*pflanzkuebel", "blumenkasten"]), (En, &["planter", "flower pot", "flower box", "flowerbox"]), (Ibero, &["floreira", "vaso", "canteiro", "jardineira", "maceta"]), (Latin, &["jardiniere", "bac fleurs", "fioriera"]), (Slav, &["donica", "kvetinac"]), (Ru, &["клумб*", "вазон*"])],
            Prop::Cabinet => &[(De, &["*schaltkasten", "*stromkasten", "*verteilerkasten", "*trafokasten"]), (En, &["cabinet", "utility box", "power box", "electric box", "junction box"]), (Ibero, &["armario eletrico", "quadro eletrico", "caixa eletrica", "armario telefonico"]), (Latin, &["armoire electrique", "coffret"]), (Slav, &["skrzynka elektryczna", "rozvadec"]), (Ru, &["электрощит*", "шкаф*"])],
            Prop::Vending => &[(De, &["*automat", "*parkscheinautomat", "*fahrscheinautomat", "packstation"]), (En, &["vending machine", "ticket machine", "parking meter", "parcel locker"]), (Ibero, &["parquimetro", "maquina bilhetes", "maquina refrigerante"]), (Latin, &["horodateur", "distributeur", "parchimetro"]), (Slav, &["parkomat", "biletomat", "paczkomat"]), (Ru, &["паркомат*", "постамат*"])],
            Prop::Statue => &[(De, &["*denkmal", "*statue"]), (En, &["statue", "monument", "memorial", "sculpture", "bust"]), (Ibero, &["estatua", "monumento", "escultura", "busto"]), (Latin, &["statua", "sculpture"]), (Slav, &["pomnik", "pomnik", "socha", "spomenik"]), (Ru, &["памятник*", "статуя", "монумент*"])],
            Prop::Flagpole => &[(De, &["*fahnenmast", "*flaggenmast", "*fahne", "*flagge"]), (En, &["flag pole", "flag"]), (Ibero, &["mastro", "bandeira", "bandera"]), (Latin, &["drapeau", "bandiera"]), (Slav, &["maszt", "flaga", "vlajka"]), (Ru, &["флаг*"])],
            Prop::Charger => &[(De, &["*ladesaule", "*ladesaeule", "ladestation"]), (En, &["charging station", "charger", "charge point", "ev charger"]), (Ibero, &["eletroposto", "carregador"]), (Latin, &["borne recharge"]), (Slav, &["ladowarka"]), (Ru, &["зарядн*"])],
            Prop::Clock => &[(De, &["*uhr", "normaluhr"]), (En, &["clock", "street clock"]), (Ibero, &["relogio", "reloj"]), (Latin, &["horloge", "orologio"]), (Slav, &["zegar", "hodiny"]), (Ru, &["часы"])],
            Prop::Shelter => &[(De, &["*unterstand", "*wartehauschen", "*wartehaeuschen", "*pavillon"]), (En, &["shelter", "gazebo", "pavilion"]), (Ibero, &["abrigo", "coreto", "quiosque", "marquesina"]), (Latin, &["abri", "pensilina"]), (Slav, &["wiata", "pristresek"]), (Ru, &["навес*", "беседк*"])],
            Prop::Fountain => &[(De, &["*brunnen", "springbrunnen"]), (En, &["fountain"]), (Ibero, &["fonte", "chafariz", "fuente"]), (Latin, &["fontaine", "fontana"]), (Slav, &["fontanna", "fontana", "kasna"]), (Ru, &["фонтан*"])],
            Prop::Car => &[],
        }
    }

    /// Whether a model of this size (width, depth, height) can be one: a name says little.
    pub fn fits(self, (w, d, h): (f64, f64, f64)) -> bool {
        let foot = w.max(d);
        let is = |foot_max: f64, lo: f64, hi: f64| foot < foot_max && (lo..hi).contains(&h);
        match self {
            Prop::Lamp => is(4.0, 3.0, 16.0),
            Prop::Bench => is(4.0, 0.3, 1.6) && foot > 0.8,
            Prop::Bin => is(1.2, 0.3, 1.8),
            Prop::Hydrant => is(1.0, 0.3, 1.6),
            Prop::Bollard => is(0.8, 0.3, 1.6),
            Prop::PostBox => is(1.5, 0.4, 2.2),
            Prop::BikeRack => is(8.0, 0.3, 1.6),
            Prop::PicnicTable => is(4.0, 0.5, 1.6) && w.min(d) > 0.8,
            Prop::PhoneBox => is(2.5, 1.4, 3.2),
            Prop::AdPillar => is(2.5, 2.0, 5.5) && w.min(d) > 0.6,
            Prop::AdBoard => is(12.0, 1.4, 9.0) && foot > 0.8,
            Prop::Container => is(7.0, 0.8, 3.0),
            Prop::Planter => is(4.0, 0.2, 2.5),
            Prop::Cabinet => is(3.0, 0.6, 2.4),
            Prop::Vending => is(4.0, 1.0, 2.8),
            Prop::Statue => is(8.0, 1.0, 14.0),
            Prop::Flagpole => is(4.0, 3.0, 16.0),
            Prop::Charger => is(2.5, 0.9, 3.0),
            Prop::Clock => is(2.5, 2.0, 8.0),
            Prop::Shelter => is(9.0, 1.9, 5.0) && foot > 1.2,
            Prop::Fountain => is(25.0, 0.4, 8.0) && w.min(d) > 0.8,
            Prop::Car => true,
        }
    }

    /// The kind a prop of the design is (None: a tree).
    pub fn of(k: rn::props::PropKind) -> Option<Prop> {
        use rn::props::PropKind as K;
        Some(match k {
            K::Tree => return None,
            K::Lamp => Prop::Lamp,
            K::Bench => Prop::Bench,
            K::Bin => Prop::Bin,
            K::Bollard => Prop::Bollard,
            K::Hydrant => Prop::Hydrant,
            K::PostBox => Prop::PostBox,
            K::BikeStand => Prop::BikeRack,
            K::PicnicTable => Prop::PicnicTable,
            K::PhoneBox => Prop::PhoneBox,
            K::AdPillar => Prop::AdPillar,
            K::AdBoard => Prop::AdBoard,
            K::Container => Prop::Container,
            K::Planter => Prop::Planter,
            K::Cabinet => Prop::Cabinet,
            K::Vending => Prop::Vending,
            K::Statue => Prop::Statue,
            K::Flagpole => Prop::Flagpole,
            K::Charger => Prop::Charger,
            K::Clock => Prop::Clock,
            K::Shelter => Prop::Shelter,
            K::Fountain => Prop::Fountain,
            K::Car => Prop::Car,
        })
    }

    pub fn label(self) -> &'static str {
        use crate::i18n::tr;
        match self {
            Prop::Lamp => tr("street lamps"),
            Prop::Bench => tr("benches"),
            Prop::Bin => tr("bins"),
            Prop::Hydrant => tr("hydrants"),
            Prop::Bollard => tr("bollards"),
            Prop::PostBox => tr("post boxes"),
            Prop::BikeRack => tr("bicycle stands"),
            Prop::PicnicTable => tr("picnic tables"),
            Prop::PhoneBox => tr("telephone boxes"),
            Prop::AdPillar => tr("advertising pillars"),
            Prop::AdBoard => tr("billboards"),
            Prop::Container => tr("waste containers"),
            Prop::Planter => tr("planters"),
            Prop::Cabinet => tr("street cabinets"),
            Prop::Vending => tr("vending machines"),
            Prop::Statue => tr("statues"),
            Prop::Flagpole => tr("flagpoles"),
            Prop::Charger => tr("charging points"),
            Prop::Clock => tr("clocks"),
            Prop::Shelter => tr("shelters"),
            Prop::Fountain => tr("fountains"),
            Prop::Car => tr("parked cars"),
        }
    }
}

/// A piece of street furniture to put: where, and `heading`: the heading from it towards its
/// street (the way a lamp's arm reaches out, a bench's seat faces the road); the model is
/// turned to it when put (see `lay`).
#[derive(Clone, Debug)]
pub struct PropPlan {
    pub at: DVec2,
    pub heading: f64,
    pub kind: Prop,
    pub mapped: bool,
    /// The street of the design it stands on.
    pub street: Option<usize>,
}

/// The street furniture and street trees of the design, as the options ask: (props, street
/// trees). Nothing on a building or in water.
pub fn plan(ev: &Evidence, opt: &Options, cat: &Catalogue, roads: Option<&RoadPlan>, keep: &Keep) -> (Vec<PropPlan>, Vec<TreePlan>) {
    let _ = ev;
    let (mut props, mut trees) = (Vec::new(), Vec::new());
    let Some(r) = roads else { return (props, trees) };
    let blocked = |p: DVec2| keep.buildings.iter().chain(keep.water.iter()).any(|b| inside(b, p));
    // (a street tree's crown does not reach far into a wall: a row along a street that runs
    // by a wall keeps its trees a little nearer it than a tree of a wood or a yard does)
    let clear = super::green::WALL_CLEAR - 1.0;
    let by_wall = |p: DVec2| {
        keep.buildings.iter().any(|b| {
            let (lo, hi) = b.iter().fold((DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)), |(a, c), q| (a.min(*q), c.max(*q)));
            p.cmpge(lo - DVec2::splat(super::green::WALL_CLEAR)).all()
                && p.cmple(hi + DVec2::splat(super::green::WALL_CLEAR)).all()
                && (0..b.len()).any(|k| crate::roads::dist_to_segment(p, b[k], b[(k + 1) % b.len()]) < clear)
        })
    };
    for (i, p) in r.design.props.iter().enumerate() {
        if blocked(p.at) {
            continue;
        }
        let Some(kind) = Prop::of(p.kind) else {
            if !opt.street_trees || cat.trees.is_empty() || by_wall(p.at) {
                continue;
            }
            // (a broadleaf street tree of the catalogue's, sized by the design's hint)
            let pick = chance(i as i64, opt.seed, 77);
            let height = 9.0 * p.scale.clamp(0.6, 1.4);
            let Some((m, scale)) = cat.tree_for(height, Some(false), false, pick).or_else(|| cat.tree_for(height, None, false, pick)) else { continue };
            trees.push(TreePlan { at: p.at, rel: m.rel.clone(), scale, heading: chance(i as i64, opt.seed, 78) * 360.0 });
            continue;
        };
        if (kind == Prop::Lamp && !opt.lamps) || (kind != Prop::Lamp && !opt.furniture) {
            continue;
        }
        props.push(PropPlan { at: p.at, heading: p.heading, kind, mapped: p.mapped, street: p.street.map(|s| s.0) });
    }
    (props, trees)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Barrier {
    Fence,
    Wall,
}

impl Barrier {
    /// Words in a decoration spline's name that make it one of these.
    pub fn words(self) -> Words {
        match self {
            Barrier::Fence => super::names::FENCE,
            Barrier::Wall => super::names::WALL,
        }
    }
}

/// A fence or wall to lay along its line (world), kept off the roadways.
#[derive(Clone, Debug)]
pub struct BarrierPlan {
    pub kind: Barrier,
    pub line: Vec<DVec2>,
}

/// OSM's fences and walls, cut where they would cross a roadway (a gate, a mapping slip) and
/// to the map's area.
pub fn barriers(ev: &Evidence, roads: Option<&RoadPlan>) -> Vec<BarrierPlan> {
    // (what the design paves: each street's band with its sidewalks, each junction's outline,
    // each path: a fence does not run down a sidewalk, and a path goes through it by a gate)
    let road = roads.map(|r| r.keepout()).unwrap_or_else(rn::props::Keepout::new);
    let mut out = Vec::new();
    for w in &ev.osm.ways {
        let kind = match w.tag("barrier") {
            "fence" | "railing" | "guard_rail" => Barrier::Fence,
            "wall" | "retaining_wall" | "city_wall" => Barrier::Wall,
            _ => continue,
        };
        let pts: Vec<DVec2> = w.pts.iter().map(|p| ev.world(*p)).collect();
        // (every metre along it looked at: a run ends where it meets a road or leaves the area)
        let mut run: Vec<DVec2> = Vec::new();
        let flush = |run: &mut Vec<DVec2>, out: &mut Vec<BarrierPlan>| {
            let len: f64 = run.windows(2).map(|q| (q[1] - q[0]).length()).sum();
            if run.len() >= 2 && len >= 3.0 {
                out.push(BarrierPlan { kind, line: rn::design::thin(run, 0.15) });
            }
            run.clear();
        };
        for seg in pts.windows(2) {
            let n = ((seg[1] - seg[0]).length().ceil() as usize).max(1);
            for i in 0..=n {
                let q = seg[0].lerp(seg[1], i as f64 / n as f64);
                if !ev.inside(q) || road.blocked(q, 0.3) {
                    flush(&mut run, &mut out);
                } else if run.last().is_none_or(|l| (*l - q).length() > 1e-6) {
                    run.push(q);
                }
            }
        }
        flush(&mut run, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_needs_the_size_that_goes_with_it() {
        assert!(Prop::Lamp.fits((0.4, 1.8, 8.0)));
        assert!(!Prop::Lamp.fits((10.0, 10.0, 8.0)), "a building is no lamp");
        assert!(Prop::Bench.fits((1.8, 0.6, 0.9)));
        assert!(!Prop::Bollard.fits((1.8, 0.6, 0.9)));
        assert!(!Prop::Clock.fits((0.4, 0.1, 0.4)), "one for a wall");
    }

    #[test]
    fn every_kind_has_its_words() {
        for k in Prop::ALL {
            assert_eq!(k.words().is_empty(), k == Prop::Car, "{k:?}");
        }
    }
}
