//! Schéma ↔ diagramme draw.io, pour qu'un agent qui ne connaît pas draw.io dessine un diagramme
//! complet : formes (catalogue étendu, bibliothèques draw.io, images), mise en forme détaillée,
//! placement automatique, exact (x, y) ou relatif (à droite de…, sous…), liens avec tracé, flèches,
//! points de passage et ancrages. Positions et styles lus d'un diagramme existant sont gardés
//! tels quels. Le guide (`guide()`) est construit à partir des mêmes tables que le code.

use super::drawio::escape;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// Formes : nom, style draw.io, taille par défaut, description.
pub const SHAPES: &[(&str, &str, f64, f64, &str)] = &[
    ("rectangle", "rounded=0;whiteSpace=wrap;html=1;", 160.0, 60.0, "rectangle (par défaut)"),
    ("arrondi", "rounded=1;whiteSpace=wrap;html=1;", 160.0, 60.0, "rectangle aux coins arrondis"),
    ("ellipse", "ellipse;whiteSpace=wrap;html=1;", 150.0, 70.0, "ellipse"),
    ("cercle", "ellipse;whiteSpace=wrap;html=1;aspect=fixed;", 80.0, 80.0, "cercle"),
    ("carre", "whiteSpace=wrap;html=1;aspect=fixed;", 80.0, 80.0, "carré"),
    ("losange", "rhombus;whiteSpace=wrap;html=1;", 150.0, 90.0, "losange (décision)"),
    ("triangle", "triangle;whiteSpace=wrap;html=1;", 80.0, 80.0, "triangle"),
    ("hexagone", "shape=hexagon;perimeter=hexagonPerimeter2;whiteSpace=wrap;html=1;fixedSize=1;", 150.0, 70.0, "hexagone"),
    ("parallelogramme", "shape=parallelogram;perimeter=parallelogramPerimeter;whiteSpace=wrap;html=1;fixedSize=1;", 160.0, 60.0, "parallélogramme (entrée / sortie de données)"),
    ("trapeze", "shape=trapezoid;perimeter=trapezoidPerimeter;whiteSpace=wrap;html=1;fixedSize=1;", 160.0, 60.0, "trapèze"),
    ("debutFin", "rounded=1;whiteSpace=wrap;html=1;arcSize=50;", 150.0, 50.0, "début / fin d'organigramme (capsule)"),
    ("processus", "shape=process;whiteSpace=wrap;html=1;backgroundOutline=1;", 160.0, 60.0, "sous-processus (barres latérales)"),
    ("delai", "shape=delay;whiteSpace=wrap;html=1;", 120.0, 60.0, "délai / attente"),
    ("entreeManuelle", "shape=manualInput;whiteSpace=wrap;html=1;", 150.0, 60.0, "saisie manuelle"),
    ("stockageInterne", "shape=internalStorage;whiteSpace=wrap;html=1;backgroundOutline=1;", 120.0, 80.0, "stockage interne"),
    ("bande", "shape=tape;whiteSpace=wrap;html=1;", 150.0, 70.0, "bande perforée"),
    ("connecteur", "ellipse;whiteSpace=wrap;html=1;aspect=fixed;", 30.0, 30.0, "petit rond de connexion"),
    ("cylindre", "shape=cylinder3;whiteSpace=wrap;html=1;boundedLbl=1;backgroundOutline=1;size=15;", 110.0, 80.0, "base de données"),
    ("file", "shape=cylinder3;whiteSpace=wrap;html=1;boundedLbl=1;backgroundOutline=1;size=15;direction=south;", 170.0, 60.0, "file de messages / topic (cylindre couché)"),
    ("document", "shape=document;whiteSpace=wrap;html=1;boundedLbl=1;", 150.0, 70.0, "document"),
    ("documents", "shape=mxgraph.flowchart.multi-document;whiteSpace=wrap;html=1;", 150.0, 75.0, "plusieurs documents"),
    ("note", "shape=note;whiteSpace=wrap;html=1;backgroundOutline=1;size=14;", 150.0, 70.0, "note (coin plié)"),
    ("carte", "shape=card;whiteSpace=wrap;html=1;", 130.0, 70.0, "carte (coin coupé)"),
    ("nuage", "ellipse;shape=cloud;whiteSpace=wrap;html=1;", 170.0, 100.0, "nuage (internet, cloud)"),
    ("cube", "shape=cube;whiteSpace=wrap;html=1;boundedLbl=1;backgroundOutline=1;darkOpacity=0.05;darkOpacity2=0.1;", 140.0, 80.0, "cube (nœud UML, serveur)"),
    ("dossier", "shape=folder;fontStyle=1;spacingTop=10;tabWidth=40;tabHeight=14;tabPosition=left;html=1;whiteSpace=wrap;", 140.0, 80.0, "dossier (paquet UML)"),
    ("composant", "shape=module;jettyWidth=8;jettyHeight=4;whiteSpace=wrap;html=1;", 150.0, 70.0, "composant UML"),
    ("acteur", "shape=umlActor;verticalLabelPosition=bottom;verticalAlign=top;html=1;outlineConnect=0;", 30.0, 60.0, "personne (acteur UML)"),
    ("classe", "verticalAlign=top;align=left;overflow=fill;html=1;whiteSpace=wrap;", 180.0, 60.0, "classe UML : 1re ligne = nom, puis attributs ; une ligne « -- » sépare attributs et méthodes"),
    ("fleche", "shape=singleArrow;whiteSpace=wrap;html=1;", 120.0, 60.0, "grosse flèche (forme)"),
    ("doubleFleche", "shape=doubleArrow;whiteSpace=wrap;html=1;", 120.0, 60.0, "grosse flèche double (forme)"),
    ("texte", "text;html=1;align=center;verticalAlign=middle;whiteSpace=wrap;", 160.0, 30.0, "texte sans cadre"),
    ("titre", "text;html=1;align=center;verticalAlign=middle;whiteSpace=wrap;fontSize=20;fontStyle=1;", 300.0, 40.0, "titre (texte sans cadre, grand, gras)"),
    ("conteneur", "swimlane;whiteSpace=wrap;html=1;startSize=30;", 200.0, 120.0, "cadre titré qui contient d'autres formes (« dans »)"),
    ("zone", "rounded=1;dashed=1;fillColor=none;verticalAlign=top;align=left;spacingLeft=10;whiteSpace=wrap;html=1;container=1;", 200.0, 120.0, "zone en pointillés qui contient d'autres formes, titre en haut à gauche"),
    ("groupe", "group;", 200.0, 120.0, "groupe invisible de formes"),
];

/// Couleurs nommées : remplissage et trait (palette de draw.io).
pub const COLORS: &[(&str, &str, &str)] = &[
    ("bleu", "#dae8fc", "#6c8ebf"),
    ("vert", "#d5e8d4", "#82b366"),
    ("jaune", "#fff2cc", "#d6b656"),
    ("orange", "#ffe6cc", "#d79b00"),
    ("rouge", "#f8cecc", "#b85450"),
    ("violet", "#e1d5e7", "#9673a6"),
    ("gris", "#f5f5f5", "#666666"),
    ("blanc", "#ffffff", "#000000"),
    ("noir", "#333333", "#000000"),
];

/// Extrémités de lien : nom, valeur draw.io, remplie.
pub const ARROWS: &[(&str, &str, bool, &str)] = &[
    ("aucune", "none", false, "pas de flèche"),
    ("classique", "classic", true, "flèche pleine (par défaut en fin de lien)"),
    ("ouverte", "open", false, "flèche ouverte (deux traits)"),
    ("bloc", "block", true, "triangle plein"),
    ("blocVide", "block", false, "triangle vide (héritage UML)"),
    ("losange", "diamond", true, "losange plein (composition UML)"),
    ("losangeVide", "diamond", false, "losange vide (agrégation UML)"),
    ("rond", "oval", true, "rond plein"),
    ("rondVide", "oval", false, "rond vide"),
    ("trait", "dash", false, "petit trait"),
    ("erUn", "ERmandOne", false, "entité-relation : un et un seul"),
    ("erZeroOuUn", "ERzeroToOne", false, "entité-relation : zéro ou un"),
    ("erUnOuPlusieurs", "ERoneToMany", false, "entité-relation : un ou plusieurs"),
    ("erZeroOuPlusieurs", "ERzeroToMany", false, "entité-relation : zéro ou plusieurs"),
    ("erPlusieurs", "ERmany", false, "entité-relation : plusieurs"),
];

/// Tracés de lien.
pub const ROUTES: &[(&str, &str, &str)] = &[
    ("orthogonal", "edgeStyle=orthogonalEdgeStyle;rounded=0;orthogonalLoop=1;jettySize=auto;", "angles droits (par défaut)"),
    ("arrondi", "edgeStyle=orthogonalEdgeStyle;rounded=1;orthogonalLoop=1;jettySize=auto;", "angles droits arrondis"),
    ("droit", "rounded=0;", "ligne droite"),
    ("courbe", "curved=1;", "courbe (avec points de passage)"),
    ("entite", "edgeStyle=entityRelationEdgeStyle;", "entité-relation (sort sur les côtés)"),
    ("coude", "edgeStyle=elbowEdgeStyle;elbow=vertical;", "un seul coude"),
];

const SIDES: &[(&str, f64, f64)] = &[("haut", 0.5, 0.0), ("bas", 0.5, 1.0), ("gauche", 0.0, 0.5), ("droite", 1.0, 0.5)];

/// Exemples du guide (vérifiés par les tests).
pub fn examples() -> Vec<(&'static str, Value)> {
    vec![
        ("Organigramme (placement automatique)", json!({
            "formes": [
                { "id": "debut", "texte": "Commande reçue", "forme": "debutFin", "couleur": "vert" },
                { "id": "stock", "texte": "En stock ?", "forme": "losange", "couleur": "jaune" },
                { "id": "envoi", "texte": "Expédier", "couleur": "bleu" },
                { "id": "achat", "texte": "Commander au fournisseur", "couleur": "orange" },
                { "id": "fin", "texte": "Terminé", "forme": "debutFin", "couleur": "vert" },
            ],
            "liens": [
                { "de": "debut", "vers": "stock" },
                { "de": "stock", "vers": "envoi", "texte": "oui" },
                { "de": "stock", "vers": "achat", "texte": "non" },
                { "de": "achat", "vers": "envoi", "trait": "pointilles" },
                { "de": "envoi", "vers": "fin" },
            ],
        })),
        ("Architecture (conteneurs, placement exact et relatif, mise en forme)", json!({
            "titre": "Architecture paiement",
            "page": { "fond": "#ffffff", "grille": true },
            "formes": [
                { "id": "titre", "texte": "Paiement — vue d'ensemble", "forme": "titre", "x": 140, "y": 10, "largeur": 460 },
                { "id": "client", "texte": "Client", "forme": "acteur", "x": 40, "y": 165 },
                { "id": "si", "texte": "Système d'information", "forme": "conteneur", "couleur": "gris", "x": 140, "y": 90, "largeur": 460, "hauteur": 200 },
                { "id": "api", "texte": "API Paiement\n(Spring Boot)", "dans": "si", "x": 30, "y": 75, "couleur": "bleu", "gras": true, "ombre": true, "lien": "https://wiki.intra/api" },
                { "id": "bdd", "texte": "PostgreSQL", "forme": "cylindre", "dans": "si", "aDroiteDe": "api", "ecart": 100, "couleur": "vert" },
                { "id": "kafka", "texte": "paiements.v1", "forme": "file", "sous": "si", "ecart": 50, "aligner": "debut", "largeur": 220, "couleur": "orange", "infobulle": "Topic Kafka" },
                { "id": "banque", "texte": "Banque", "forme": "nuage", "remplissage": "#ffffff", "contour": "#b85450", "epaisseur": 2, "aDroiteDe": "si", "ecart": 100 },
            ],
            "liens": [
                { "de": "client", "vers": "api", "texte": "HTTPS", "epaisseur": 2 },
                { "de": "api", "vers": "bdd", "texte": "SQL", "fin": "aucune", "trace": "droit" },
                { "de": "api", "vers": "kafka", "texte": "publie", "trait": "pointilles", "sortie": "bas", "entree": "haut" },
                { "de": "api", "vers": "banque", "texte": "autorisation", "debut": "classique", "couleur": "#b85450", "sortie": "haut", "entree": "haut", "points": [[250, 70], [785, 70]] },
            ],
        })),
        ("Modèle de données (classes UML, entité-relation)", json!({
            "formes": [
                { "id": "client", "texte": "Client\n+ id : UUID\n+ nom : String\n--\n+ commandes() : List", "forme": "classe" },
                { "id": "commande", "texte": "Commande\n+ id : UUID\n+ total : Decimal", "forme": "classe", "aDroiteDe": "client", "ecart": 120 },
            ],
            "liens": [{ "de": "client", "vers": "commande", "trace": "entite", "debut": "erUn", "fin": "erZeroOuPlusieurs" }],
        })),
    ]
}

/// Résumé du format, dans la description du paramètre « schema ».
pub const GUIDE: &str = "Diagramme : { titre?, sens?: vertical | horizontal, formes: [{ id, texte, forme?, couleur?, dans?, x?, y?, largeur?, hauteur?, aDroiteDe? / sous? …, style? … }], liens?: [{ de, vers, texte?, trace?, debut?, fin?, trait?, points? … }] }. Sans position, Ocekour place les formes. Détail de toutes les options (formes, couleurs, mise en forme, placement, flèches) et exemples : confluence_diagramme_aide.";

/// Guide complet du format, pour l'outil d'aide.
pub fn guide() -> Value {
    let props = |list: &[(&str, &str)]| -> Value { Value::Object(list.iter().map(|(k, v)| (k.to_string(), json!(v))).collect()) };
    json!({
        "principe": "Un diagramme = des formes (boîtes, icônes, textes, conteneurs) et des liens (flèches) entre elles. Donnez seulement ce qui compte : sans position, Ocekour place les formes en couches dans le sens des liens ; ajoutez x / y (ou aDroiteDe, sous…) pour un placement précis. Coordonnées en pixels, origine en haut à gauche ; dans un conteneur, relatives au conteneur. Pour modifier un diagramme : confluence_diagramme_lire, puis renvoyez son schéma modifié (positions et « style » gardés = apparence gardée).",
        "schema": props(&[
            ("titre", "nom de la page du diagramme"),
            ("sens", "vertical (haut → bas, défaut) ou horizontal (gauche → droite) : sens du placement automatique"),
            ("espacement", "{ couches: 80, formes: 60 } : écarts du placement automatique, en pixels"),
            ("page", "{ largeur, hauteur, fond: couleur, grille: true / false }"),
            ("formes", "liste des formes (voir « forme »)"),
            ("liens", "liste des liens (voir « lien »)"),
        ]),
        "forme": props(&[
            ("id", "identifiant unique (sert aux liens, à « dans » et au placement relatif)"),
            ("texte", "libellé ; \\n pour un retour à la ligne"),
            ("html", "true : « texte » est du HTML (<b>, <i>, <ul>, <table>, <font color>…)"),
            ("forme", "type de forme (voir « formes »), ou une forme des bibliothèques draw.io : mxgraph.aws4.lambda_function, mxgraph.kubernetes.icon…"),
            ("image", "URL d'une image (icône, logo) : la forme devient cette image, texte dessous"),
            ("dans", "id du conteneur qui contient la forme (conteneur, zone, groupe, ou toute forme)"),
            ("x, y", "position exacte du coin haut gauche, en pixels"),
            ("largeur, hauteur", "taille exacte, en pixels (sinon : d'après le texte)"),
            ("aDroiteDe, aGaucheDe, sous, auDessusDe", "id d'une forme du même conteneur : placement relatif"),
            ("ecart", "écart du placement relatif (40 par défaut)"),
            ("aligner", "placement relatif : debut, centre (défaut) ou fin, sur l'autre axe"),
            ("couleur", "couleur nommée (remplissage + trait assortis) ou #rrggbb"),
            ("remplissage", "couleur de fond (#rrggbb, nom, ou aucun)"),
            ("degrade", "seconde couleur : dégradé vers celle-ci"),
            ("contour", "couleur du trait (#rrggbb, nom, ou aucun)"),
            ("epaisseur", "épaisseur du trait, en pixels"),
            ("pointilles", "true : contour en pointillés"),
            ("arrondi", "true / false : coins arrondis"),
            ("ombre", "true : ombre portée"),
            ("opacite", "0 à 100"),
            ("rotation", "angle en degrés"),
            ("texteCouleur", "couleur du texte"),
            ("police", "famille de police (Helvetica, Courier New…)"),
            ("taillePolice", "taille du texte, en points (12 par défaut)"),
            ("gras, italique, souligne", "true / false"),
            ("alignement", "gauche, centre ou droite (texte)"),
            ("alignementVertical", "haut, milieu ou bas (texte)"),
            ("positionTexte", "dedans (défaut), dessous, dessus, gauche ou droite (texte hors de la forme)"),
            ("lien", "URL ouverte au clic sur la forme"),
            ("infobulle", "texte affiché au survol"),
            ("style", "style draw.io brut (clé=valeur;…) : seul, il remplace le style ; avec « forme », il le complète. C'est ce que renvoie confluence_diagramme_lire"),
        ]),
        "lien": props(&[
            ("de, vers", "ids des formes reliées"),
            ("id", "identifiant (facultatif)"),
            ("texte", "libellé du lien"),
            ("trace", "tracé (voir « traces »)"),
            ("trait", "plein (défaut) ou pointilles"),
            ("debut, fin", "extrémités (voir « fleches ») ; par défaut aucune au début, classique à la fin"),
            ("fleche", "raccourci : simple (défaut), double ou aucune"),
            ("couleur", "couleur du trait"),
            ("epaisseur", "épaisseur, en pixels"),
            ("texteCouleur, taillePolice, gras", "mise en forme du libellé"),
            ("sortie, entree", "côté d'accroche sur la forme de départ / d'arrivée : haut, bas, gauche, droite, ou [x, y] entre 0 et 1"),
            ("points", "points de passage [[x, y], …], en pixels (coordonnées de la page)"),
            ("style", "style draw.io brut (comme pour les formes)"),
        ]),
        "formes": Value::Object(SHAPES.iter().map(|s| (s.0.to_string(), json!(s.4))).collect()),
        "couleurs": COLORS.iter().map(|c| c.0).collect::<Vec<_>>(),
        "fleches": Value::Object(ARROWS.iter().map(|a| (a.0.to_string(), json!(a.3))).collect()),
        "traces": Value::Object(ROUTES.iter().map(|r| (r.0.to_string(), json!(r.2))).collect()),
        "bibliotheques": "Formes draw.io utilisables dans « forme » (le nom doit exister dans draw.io) : mxgraph.aws4.* (AWS), mxgraph.azure.*, mxgraph.gcp2.*, mxgraph.kubernetes.*, mxgraph.cisco.*, mxgraph.network.*, mxgraph.flowchart.*, mxgraph.bpmn.*, mxgraph.basic.*, mxgraph.arrows2.*… En cas de doute, préférez une forme du catalogue ou « image ».",
        "styleBrut": "Clés de style draw.io utiles dans « style » : fillColor, strokeColor, strokeWidth, dashed=1, dashPattern=8 4, rounded=1, arcSize, shadow=1, opacity, fontColor, fontSize, fontFamily, fontStyle (1 gras, 2 italique, 4 souligné, additionnés), align, verticalAlign, labelPosition, verticalLabelPosition, spacing, rotation, glass=1, sketch=1 (style dessiné à la main), shape=…, image=…, container=1.",
        "exemples": examples().into_iter().map(|(t, s)| json!({ "titre": t, "schema": s })).collect::<Vec<_>>(),
        "xml": "Pour un besoin hors schéma (calques, plusieurs pages…), donnez « xml » : un <mxfile> ou <mxGraphModel> draw.io (confluence_diagramme_lire avec xml: true le renvoie).",
    })
}

// --- Lecture du schéma ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct Shape {
    id: String,
    label: String,
    style: String,
    container: bool,
    header: f64,
    inside: Option<String>,
    pos: Option<(f64, f64)>,
    size: (f64, f64),
    relative: Option<(String, String, f64, String)>,
    link: Option<String>,
    tooltip: Option<String>,
}

#[derive(Debug, Clone)]
struct Link {
    id: String,
    from: String,
    to: String,
    label: String,
    style: String,
    points: Vec<(f64, f64)>,
}

struct Layout {
    horizontal: bool,
    gap_main: f64,
    gap_cross: f64,
}

fn text_of(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn hex_color(c: &str, what: &str) -> anyhow::Result<String> {
    let c = c.trim();
    if c == "aucun" || c == "none" { return Ok("none".into()); }
    if let Some((_, fill, _)) = COLORS.iter().find(|x| x.0 == c.to_lowercase()) { return Ok(fill.to_string()); }
    static HEX: Lazy<Regex> = Lazy::new(|| Regex::new(r"^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6})$").unwrap());
    if HEX.is_match(c) { return Ok(c.to_string()); }
    anyhow::bail!("{what} : couleur « {c} » inconnue ({}, #rrggbb ou aucun).", COLORS.iter().map(|c| c.0).collect::<Vec<_>>().join(", "))
}

fn bool_of(v: &Value) -> Option<bool> { v.as_bool() }

/// Clés de mise en forme communes aux formes et aux liens.
fn format_keys(f: &Value, style: &mut String, what: &str) -> anyhow::Result<()> {
    let mut push = |k: &str, v: String| style.push_str(&format!("{k}={v};"));
    if let Some(c) = f["texteCouleur"].as_str() { push("fontColor", hex_color(c, what)?); }
    if let Some(p) = f["police"].as_str() { push("fontFamily", p.replace(';', " ")); }
    if let Some(n) = f["taillePolice"].as_f64() { push("fontSize", n.to_string()); }
    let font = [("gras", 1), ("italique", 2), ("souligne", 4)].iter().filter(|(k, _)| bool_of(&f[*k]) == Some(true)).map(|(_, b)| b).sum::<i32>();
    if font > 0 || ["gras", "italique", "souligne"].iter().any(|k| bool_of(&f[*k]) == Some(false)) { push("fontStyle", font.to_string()); }
    if let Some(e) = f["epaisseur"].as_f64() { push("strokeWidth", e.to_string()); }
    if let Some(o) = f["opacite"].as_f64() { push("opacity", o.clamp(0.0, 100.0).to_string()); }
    Ok(())
}

fn shape_style(f: &Value, kind: Option<&str>, has_children: bool, id: &str) -> anyhow::Result<(String, (f64, f64))> {
    let what = format!("Forme « {id} »");
    let raw = f["style"].as_str().filter(|s| !s.trim().is_empty());
    let (mut style, mut base) = if let Some(url) = f["image"].as_str() {
        (format!("shape=image;html=1;verticalLabelPosition=bottom;verticalAlign=top;imageAspect=0;aspect=fixed;image={};", url.replace(';', "%3B")), (60.0, 60.0))
    } else {
        match kind {
            None if raw.is_some() => (String::new(), (160.0, 60.0)),
            None if has_children => (SHAPES.iter().find(|s| s.0 == "conteneur").unwrap().1.to_string(), (200.0, 120.0)),
            None => (SHAPES[0].1.to_string(), (SHAPES[0].2, SHAPES[0].3)),
            Some(k) => match SHAPES.iter().find(|s| s.0 == k) {
                Some(s) => (s.1.to_string(), (s.2, s.3)),
                None if k.starts_with("mxgraph.") => (format!("shape={k};whiteSpace=wrap;html=1;"), (80.0, 80.0)),
                None => anyhow::bail!("{what} : forme « {k} » inconnue. Formes : {} ; ou mxgraph.… (bibliothèques draw.io).", SHAPES.iter().map(|s| s.0).collect::<Vec<_>>().join(", ")),
            },
        }
    };
    if let Some(r) = raw { style.push_str(r.trim()); if !style.ends_with(';') { style.push(';'); } }
    let mut push = |k: &str, v: String| style.push_str(&format!("{k}={v};"));
    if let Some(c) = f["couleur"].as_str() {
        match COLORS.iter().find(|x| x.0 == c.trim().to_lowercase()) {
            Some((_, fill, stroke)) => { push("fillColor", fill.to_string()); push("strokeColor", stroke.to_string()); }
            None => push("fillColor", hex_color(c, &what)?),
        }
    }
    if let Some(c) = f["remplissage"].as_str() { push("fillColor", hex_color(c, &what)?); }
    if let Some(c) = f["degrade"].as_str() { push("gradientColor", hex_color(c, &what)?); }
    if let Some(c) = f["contour"].as_str() { push("strokeColor", hex_color(c, &what)?); }
    if let Some(b) = bool_of(&f["pointilles"]) { push("dashed", (b as i32).to_string()); }
    if let Some(b) = bool_of(&f["arrondi"]) { push("rounded", (b as i32).to_string()); }
    if let Some(b) = bool_of(&f["ombre"]) { push("shadow", (b as i32).to_string()); }
    if let Some(r) = f["rotation"].as_f64() { push("rotation", r.to_string()); }
    if let Some(a) = f["alignement"].as_str() {
        push("align", match a { "gauche" => "left", "centre" => "center", "droite" => "right", o => anyhow::bail!("{what} : alignement « {o} » inconnu (gauche, centre, droite).") }.into());
    }
    if let Some(a) = f["alignementVertical"].as_str() {
        push("verticalAlign", match a { "haut" => "top", "milieu" => "middle", "bas" => "bottom", o => anyhow::bail!("{what} : alignementVertical « {o} » inconnu (haut, milieu, bas).") }.into());
    }
    match f["positionTexte"].as_str() {
        None | Some("dedans") => {}
        Some("dessous") => style.push_str("verticalLabelPosition=bottom;verticalAlign=top;labelPosition=center;align=center;"),
        Some("dessus") => style.push_str("verticalLabelPosition=top;verticalAlign=bottom;labelPosition=center;align=center;"),
        Some("gauche") => style.push_str("labelPosition=left;verticalLabelPosition=middle;align=right;verticalAlign=middle;"),
        Some("droite") => style.push_str("labelPosition=right;verticalLabelPosition=middle;align=left;verticalAlign=middle;"),
        Some(o) => anyhow::bail!("{what} : positionTexte « {o} » inconnue (dedans, dessous, dessus, gauche, droite)."),
    }
    format_keys(f, &mut style, &what)?;
    if has_children && !style.contains("swimlane") && !style.contains("container=1") && !style.starts_with("group") { style.push_str("container=1;"); }
    if kind == Some("classe") { base.1 = base.1.max(0.0); }
    Ok((style, base))
}

fn html_text(text: &str) -> String {
    text.split('\n').map(|l| l.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")).collect::<Vec<_>>().join("<br>")
}

/// Classe UML : nom, attributs, « -- », méthodes.
fn class_label(text: &str) -> String {
    let mut lines = text.lines();
    let name = html_text(lines.next().unwrap_or_default());
    let rest: Vec<&str> = lines.collect();
    let mut out = format!(r#"<p style="margin:0px;margin-top:4px;text-align:center;"><b>{name}</b></p>"#);
    for part in rest.split(|l| l.trim() == "--") {
        out.push_str(r#"<hr size="1" style="border-style:solid;">"#);
        out.push_str(&format!(r#"<p style="margin:0px;margin-left:4px;">{}</p>"#, part.iter().map(|l| html_text(l)).collect::<Vec<_>>().join("<br>")));
    }
    out
}

/// Taille d'après le texte (environ 7 px par caractère, 18 px par ligne).
fn fit(text: &str, base: (f64, f64), kind: Option<&str>) -> (f64, f64) {
    if matches!(kind, Some("acteur" | "cercle" | "carre" | "connecteur" | "triangle")) || text.is_empty() { return base; }
    let lines: Vec<&str> = text.lines().filter(|l| l.trim() != "--").collect();
    let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
    let w = (longest * 7.0 + 30.0).clamp(base.0, 360.0);
    let wrapped: f64 = lines.iter().map(|l| ((l.chars().count() as f64 * 7.0 + 30.0) / w).ceil().max(1.0)).sum();
    if kind == Some("classe") {
        // Nom (26 px), une ligne par membre, un séparateur par section.
        let sections = text.lines().filter(|l| l.trim() == "--").count() as f64 + 1.0;
        return (w.round(), (26.0 + (wrapped - 1.0) * 18.0 + sections * 8.0 + 6.0).max(base.1).round());
    }
    (w.round(), (wrapped * 18.0 + 24.0).max(base.1).round())
}

fn side(v: &Value, what: &str) -> anyhow::Result<Option<(f64, f64)>> {
    match v {
        Value::Null => Ok(None),
        Value::String(s) => SIDES.iter().find(|x| x.0 == s).map(|x| Some((x.1, x.2))).ok_or_else(|| anyhow::anyhow!("{what} : côté « {s} » inconnu (haut, bas, gauche, droite, ou [x, y]).")),
        Value::Array(a) if a.len() == 2 => Ok(Some((a[0].as_f64().unwrap_or(0.5).clamp(0.0, 1.0), a[1].as_f64().unwrap_or(0.5).clamp(0.0, 1.0)))),
        _ => anyhow::bail!("{what} : côté attendu (haut, bas, gauche, droite, ou [x, y])."),
    }
}

fn arrow(name: &str, what: &str) -> anyhow::Result<(&'static str, bool)> {
    ARROWS.iter().find(|a| a.0 == name).map(|a| (a.1, a.2)).ok_or_else(|| anyhow::anyhow!("{what} : flèche « {name} » inconnue. Flèches : {}.", ARROWS.iter().map(|a| a.0).collect::<Vec<_>>().join(", ")))
}

/// Point d'accroche voulu (repère de la page) → repère de la forme : draw.io fait tourner les
/// points d'accroche avec les formes orientées (`direction=south|north|west`).
fn unrotate((x, y): (f64, f64), style: &str) -> (f64, f64) {
    if style.contains("direction=south") {
        (y, 1.0 - x)
    } else if style.contains("direction=north") {
        (1.0 - y, x)
    } else if style.contains("direction=west") {
        (1.0 - x, 1.0 - y)
    } else {
        (x, y)
    }
}

fn link_style(l: &Value, what: &str, from_style: &str, to_style: &str) -> anyhow::Result<String> {
    let raw = l["style"].as_str().filter(|s| !s.trim().is_empty());
    let has_route = !l["trace"].is_null();
    let mut style = match (raw, has_route) {
        (Some(_), false) => String::new(),
        _ => {
            let r = l["trace"].as_str().unwrap_or("orthogonal");
            let route = ROUTES.iter().find(|x| x.0 == r).ok_or_else(|| anyhow::anyhow!("{what} : tracé « {r} » inconnu. Tracés : {}.", ROUTES.iter().map(|x| x.0).collect::<Vec<_>>().join(", ")))?;
            format!("{}html=1;", route.1)
        }
    };
    if let Some(r) = raw { style.push_str(r.trim()); if !style.ends_with(';') { style.push(';'); } }
    match l["trait"].as_str() {
        None | Some("plein") => {}
        Some("pointilles") => style.push_str("dashed=1;"),
        Some(o) => anyhow::bail!("{what} : trait « {o} » inconnu (plein, pointilles)."),
    }
    match l["fleche"].as_str() {
        None | Some("simple") => {}
        Some("double") => style.push_str("startArrow=classic;startFill=1;endArrow=classic;endFill=1;"),
        Some("aucune") => style.push_str("endArrow=none;"),
        Some(o) => anyhow::bail!("{what} : fleche « {o} » inconnue (simple, double, aucune)."),
    }
    for (key, name) in [("debut", "start"), ("fin", "end")] {
        if let Some(a) = l[key].as_str() {
            let (v, fill) = arrow(a, what)?;
            style.push_str(&format!("{name}Arrow={v};{name}Fill={};", fill as i32));
        }
    }
    if let Some(c) = l["couleur"].as_str() { style.push_str(&format!("strokeColor={};", hex_color(c, what)?)); }
    for (key, prefix, shape) in [("sortie", "exit", from_style), ("entree", "entry", to_style)] {
        if let Some(point) = side(&l[key], what)? {
            let (x, y) = unrotate(point, shape);
            style.push_str(&format!("{prefix}X={x};{prefix}Y={y};{prefix}Dx=0;{prefix}Dy=0;"));
        }
    }
    format_keys(l, &mut style, what)?;
    Ok(style)
}

struct Parsed {
    shapes: Vec<Shape>,
    links: Vec<Link>,
    layout: Layout,
    title: Option<String>,
    page: Option<Value>,
}

pub const SCHEMA_KEYS: &[&str] = &["titre", "sens", "espacement", "page", "formes", "liens", "avertissements"];
pub const SHAPE_KEYS: &[&str] = &[
    "id", "texte", "html", "forme", "image", "dans", "x", "y", "largeur", "hauteur", "aDroiteDe", "aGaucheDe", "sous", "auDessusDe", "ecart", "aligner",
    "couleur", "remplissage", "degrade", "contour", "epaisseur", "pointilles", "arrondi", "ombre", "opacite", "rotation", "texteCouleur", "police",
    "taillePolice", "gras", "italique", "souligne", "alignement", "alignementVertical", "positionTexte", "lien", "infobulle", "style",
];
pub const LINK_KEYS: &[&str] = &[
    "id", "de", "vers", "texte", "html", "trace", "trait", "debut", "fin", "fleche", "couleur", "epaisseur", "texteCouleur", "taillePolice", "gras",
    "italique", "souligne", "opacite", "sortie", "entree", "points", "style",
];

/// Clé inconnue : erreur (une faute de frappe ne doit pas passer inaperçue).
fn known_keys(v: &Value, keys: &[&str], what: &str) -> anyhow::Result<()> {
    if let Some(o) = v.as_object() {
        if let Some(k) = o.keys().find(|k| !keys.contains(&k.as_str())) {
            anyhow::bail!("{what} : clé « {k} » inconnue. Clés : {}.", keys.join(", "));
        }
    }
    Ok(())
}

fn parse(v: &Value) -> anyhow::Result<Parsed> {
    known_keys(v, SCHEMA_KEYS, "Schéma")?;
    for (i, f) in v["formes"].as_array().into_iter().flatten().enumerate() { known_keys(f, SHAPE_KEYS, &format!("Forme {}", i + 1))?; }
    for (i, l) in v["liens"].as_array().into_iter().flatten().enumerate() { known_keys(l, LINK_KEYS, &format!("Lien {}", i + 1))?; }
    let horizontal = match v["sens"].as_str().unwrap_or("vertical") {
        "vertical" => false,
        "horizontal" => true,
        other => anyhow::bail!("Sens « {other} » inconnu : vertical ou horizontal."),
    };
    let layout = Layout { horizontal, gap_main: v["espacement"]["couches"].as_f64().unwrap_or(80.0), gap_cross: v["espacement"]["formes"].as_f64().unwrap_or(60.0) };
    let Some(items) = v["formes"].as_array().filter(|a| !a.is_empty()) else { anyhow::bail!("Le schéma doit contenir au moins une forme (« formes »). Voir confluence_diagramme_aide.") };
    let parents: HashSet<String> = items.iter().filter_map(|f| f["dans"].as_str().map(str::to_string)).collect();
    let mut shapes = vec![];
    let mut ids = HashSet::new();
    for (i, f) in items.iter().enumerate() {
        let id = match &f["id"] { Value::Null => format!("f{}", i + 1), other => text_of(other) };
        if id.is_empty() || id == "0" || id == "1" { anyhow::bail!("Forme {} : id « {id} » réservé ou vide.", i + 1); }
        if !ids.insert(id.clone()) { anyhow::bail!("Deux formes ont l'id « {id} »."); }
        let kind = f["forme"].as_str();
        let text = text_of(&f["texte"]);
        let (style, base) = shape_style(f, kind, parents.contains(&id), &id)?;
        let label = if f["html"].as_bool() == Some(true) { text.clone() } else if kind == Some("classe") { class_label(&text) } else { html_text(&text) };
        let container = parents.contains(&id) || style.contains("swimlane") || style.contains("container=1") || style.starts_with("group");
        let header = if style.contains("swimlane") {
            static START: Lazy<Regex> = Lazy::new(|| Regex::new(r"startSize=(\d+)").unwrap());
            START.captures(&style).and_then(|c| c[1].parse().ok()).unwrap_or(26.0)
        } else if style.contains("container=1") { 20.0 } else { 0.0 };
        let fitted = if f["html"].as_bool() == Some(true) { base } else { fit(&text, base, kind) };
        let size = (f["largeur"].as_f64().unwrap_or(fitted.0), f["hauteur"].as_f64().unwrap_or(fitted.1));
        let pos = match (f["x"].as_f64(), f["y"].as_f64()) {
            (Some(x), Some(y)) => Some((x, y)),
            (None, None) => None,
            _ => anyhow::bail!("Forme « {id} » : donnez x et y ensemble."),
        };
        let rel: Vec<(&str, String)> = ["aDroiteDe", "aGaucheDe", "sous", "auDessusDe"].iter().filter_map(|k| f[*k].as_str().map(|r| (*k, r.to_string()))).collect();
        if rel.len() > 1 || (!rel.is_empty() && pos.is_some()) { anyhow::bail!("Forme « {id} » : un seul placement (x / y, ou aDroiteDe, aGaucheDe, sous, auDessusDe)."); }
        let align = f["aligner"].as_str().unwrap_or("centre");
        if !["debut", "centre", "fin"].contains(&align) { anyhow::bail!("Forme « {id} » : aligner « {align} » inconnu (debut, centre, fin)."); }
        let relative = rel.into_iter().next().map(|(k, r)| (k.to_string(), r, f["ecart"].as_f64().unwrap_or(40.0), align.to_string()));
        shapes.push(Shape {
            id, label, style, container, header, inside: f["dans"].as_str().map(str::to_string), pos, size, relative,
            link: f["lien"].as_str().map(str::to_string), tooltip: f["infobulle"].as_str().map(str::to_string),
        });
    }
    let parent_of = |id: &str| shapes.iter().find(|x| x.id == id).and_then(|x| x.inside.clone());
    for s in &shapes {
        if let Some(p) = &s.inside {
            if !ids.contains(p) { anyhow::bail!("Forme « {} » : « dans » désigne « {p} », qui n'est pas une forme.", s.id); }
            let mut seen = HashSet::from([s.id.clone()]);
            let mut cur = Some(p.clone());
            while let Some(c) = cur {
                if !seen.insert(c.clone()) { anyhow::bail!("Conteneurs en boucle autour de « {} ».", s.id); }
                cur = parent_of(&c);
            }
        }
        if let Some((k, r, _, _)) = &s.relative {
            if !ids.contains(r) { anyhow::bail!("Forme « {} » : {k} désigne « {r} », qui n'est pas une forme.", s.id); }
            if parent_of(r) != s.inside { anyhow::bail!("Forme « {} » : {k} « {r} » doit être dans le même conteneur.", s.id); }
        }
    }
    let mut links = vec![];
    for (i, l) in v["liens"].as_array().into_iter().flatten().enumerate() {
        let what = format!("Lien {}", i + 1);
        let (from, to) = (text_of(&l["de"]), text_of(&l["vers"]));
        for end in [&from, &to] {
            if !ids.contains(end) { anyhow::bail!("{what} : « {end} » n'est pas l'id d'une forme."); }
        }
        let id = match &l["id"] { Value::Null => format!("l{}", i + 1), other => text_of(other) };
        if !ids.insert(id.clone()) { anyhow::bail!("Id « {id} » utilisé deux fois."); }
        let points = l["points"].as_array().into_iter().flatten().filter_map(|p| Some((p.get(0)?.as_f64()?, p.get(1)?.as_f64()?))).collect();
        let label = if l["html"].as_bool() == Some(true) { text_of(&l["texte"]) } else { html_text(&text_of(&l["texte"])) };
        let style_of = |id: &str| shapes.iter().find(|s| s.id == id).map(|s| s.style.clone()).unwrap_or_default();
        let style = link_style(l, &what, &style_of(&from), &style_of(&to))?;
        links.push(Link { id, from, to, label, style, points });
    }
    Ok(Parsed { shapes, links, layout, title: v["titre"].as_str().map(str::to_string), page: v.get("page").cloned() })
}

// --- Placement ---------------------------------------------------------------------------------

const PAD: f64 = 20.0;

type Geo = HashMap<String, ((f64, f64), (f64, f64))>;

/// Place les formes d'un même parent (positions relatives au parent).
fn layout(parent: Option<&str>, p: &Parsed, out: &mut Geo, bends: &mut Vec<Bend>) -> anyhow::Result<()> {
    let shapes = &p.shapes;
    let group: Vec<&Shape> = shapes.iter().filter(|s| s.inside.as_deref() == parent).collect();
    let header = parent.and_then(|id| shapes.iter().find(|s| s.id == id)).map(|s| s.header).unwrap_or(0.0);
    // Tailles (conteneurs : d'après leur contenu, sauf taille donnée plus grande).
    for s in &group {
        let mut size = s.size;
        if s.container && shapes.iter().any(|c| c.inside.as_deref() == Some(s.id.as_str())) {
            layout(Some(&s.id), p, out, bends)?;
            let inner: Vec<_> = shapes.iter().filter(|c| c.inside.as_deref() == Some(s.id.as_str())).filter_map(|c| out.get(&c.id)).collect();
            let w = inner.iter().map(|((x, _), (w, _))| x + w).fold(0.0, f64::max) + PAD;
            let h = inner.iter().map(|((_, y), (_, h))| y + h).fold(0.0, f64::max) + PAD;
            size = (size.0.max(w), size.1.max(h));
        }
        out.insert(s.id.clone(), ((f64::NAN, f64::NAN), size));
    }
    for s in group.iter().filter(|s| s.pos.is_some()) {
        let size = out[&s.id].1;
        out.insert(s.id.clone(), (s.pos.unwrap(), size));
    }
    let free: Vec<&Shape> = group.iter().filter(|s| s.pos.is_none() && s.relative.is_none()).copied().collect();
    let fixed: Vec<&Shape> = group.iter().filter(|s| s.pos.is_some()).copied().collect();
    if !free.is_empty() { auto(parent, header, &free, &fixed, p, out, bends); }
    // Placement relatif, dans l'ordre des dépendances.
    let mut pending: Vec<&Shape> = group.iter().filter(|s| s.relative.is_some()).copied().collect();
    while !pending.is_empty() {
        let before = pending.len();
        pending.retain(|s| {
            let (k, r, gap, align) = s.relative.as_ref().unwrap();
            let ((rx, ry), (rw, rh)) = out[r];
            if rx.is_nan() { return true; }
            let (w, h) = out[&s.id].1;
            let cross = |start: f64, len: f64, own: f64| match align.as_str() { "debut" => start, "fin" => start + len - own, _ => start + (len - own) / 2.0 };
            let pos = match k.as_str() {
                "aDroiteDe" => (rx + rw + gap, cross(ry, rh, h)),
                "aGaucheDe" => (rx - gap - w, cross(ry, rh, h)),
                "sous" => (cross(rx, rw, w), ry + rh + gap),
                _ => (cross(rx, rw, w), ry - gap - h),
            };
            out.insert(s.id.clone(), (pos, (w, h)));
            false
        });
        if pending.len() == before { anyhow::bail!("Placement relatif en boucle autour de « {} ».", pending[0].id); }
    }
    // Dans un conteneur, rien au-dessus de l'en-tête ni à gauche du bord.
    if parent.is_some() {
        let ids: Vec<&str> = group.iter().map(|s| s.id.as_str()).collect();
        let min_x = ids.iter().map(|i| out[*i].0.0).fold(f64::MAX, f64::min);
        let min_y = ids.iter().map(|i| out[*i].0.1).fold(f64::MAX, f64::min);
        let (dx, dy) = ((PAD - min_x).max(0.0), (header + PAD / 2.0 - min_y).max(0.0));
        if (dx > 0.0 || dy > 0.0) && group.iter().all(|s| s.pos.is_none()) {
            for i in ids {
                let ((x, y), s) = out[i];
                out.insert(i.to_string(), ((x + dx, y + dy), s));
            }
        }
    }
    Ok(())
}

/// Points de passage d'un lien qui saute des couches : conteneur, formes reliées (représentants
/// dans ce conteneur), points relatifs au conteneur.
struct Bend {
    parent: Option<String>,
    from: String,
    to: String,
    points: Vec<(f64, f64)>,
}

/// Placement automatique en couches (sens des liens), sous / à droite des formes déjà placées.
/// Un lien qui saute des couches y réserve une place (nœud fictif) et passe par là : il ne
/// traverse pas les formes des couches intermédiaires. Chaque forme est centrée sur ses voisines.
fn auto(parent: Option<&str>, header: f64, free: &[&Shape], fixed: &[&Shape], p: &Parsed, out: &mut Geo, bends: &mut Vec<Bend>) {
    let (horizontal, gap_main, gap_cross) = (p.layout.horizontal, p.layout.gap_main, p.layout.gap_cross);
    let origin = if parent.is_some() { (PAD, header + PAD / 2.0 + 10.0) } else { (40.0, 40.0) };
    let start = if fixed.is_empty() {
        origin
    } else if horizontal {
        (fixed.iter().map(|s| out[&s.id].0.0 + out[&s.id].1.0).fold(0.0, f64::max) + gap_main, origin.1)
    } else {
        (origin.0, fixed.iter().map(|s| out[&s.id].0.1 + out[&s.id].1.1).fold(0.0, f64::max) + gap_main)
    };
    let index: HashMap<&str, usize> = free.iter().enumerate().map(|(i, s)| (s.id.as_str(), i)).collect();
    let owner = |id: &str| -> Option<usize> {
        let mut cur = Some(id.to_string());
        while let Some(c) = cur {
            if let Some(i) = index.get(c.as_str()) { return Some(*i); }
            cur = p.shapes.iter().find(|x| x.id == c).and_then(|x| x.inside.clone());
        }
        None
    };
    let n = free.len();
    let mut next: Vec<Vec<usize>> = vec![vec![]; n];
    for l in &p.links {
        if let (Some(a), Some(b)) = (owner(&l.from), owner(&l.to)) {
            if a != b && !next[a].contains(&b) { next[a].push(b); }
        }
    }
    // Arcs qui ferment un cycle retirés, puis couche = plus long chemin.
    let mut state = vec![0u8; n];
    let mut dag: Vec<Vec<usize>> = vec![vec![]; n];
    fn dfs(v: usize, next: &[Vec<usize>], state: &mut [u8], dag: &mut [Vec<usize>]) {
        state[v] = 1;
        for &w in &next[v] {
            match state[w] {
                0 => {
                    dag[v].push(w);
                    dfs(w, next, state, dag);
                }
                2 => dag[v].push(w),
                _ => {}
            }
        }
        state[v] = 2;
    }
    for v in 0..n {
        if state[v] == 0 { dfs(v, &next, &mut state, &mut dag); }
    }
    let mut rank = vec![0usize; n];
    for _ in 0..n {
        let mut changed = false;
        for v in 0..n {
            for &w in &dag[v] {
                if rank[w] < rank[v] + 1 {
                    rank[w] = rank[v] + 1;
                    changed = true;
                }
            }
        }
        if !changed { break; }
    }
    // Nœuds : formes (0..n), puis nœuds fictifs des liens longs.
    let split = |s: (f64, f64)| if horizontal { (s.0, s.1) } else { (s.1, s.0) };
    let mut cross: Vec<f64> = free.iter().map(|s| split(out[&s.id].1).1).collect();
    let mut layer: Vec<usize> = rank.clone();
    let mut succ: Vec<Vec<usize>> = vec![vec![]; n];
    let mut chains: Vec<(usize, usize, Vec<usize>)> = vec![];
    for v in 0..n {
        for &w in &dag[v] {
            let mut prev = v;
            let mut dummies = vec![];
            for r in rank[v] + 1..rank[w] {
                let d = cross.len();
                cross.push(DUMMY);
                layer.push(r);
                succ.push(vec![]);
                succ[prev].push(d);
                dummies.push(d);
                prev = d;
            }
            succ[prev].push(w);
            if !dummies.is_empty() { chains.push((v, w, dummies)); }
        }
    }
    let total = cross.len();
    let mut pred: Vec<Vec<usize>> = vec![vec![]; total];
    for v in 0..total {
        for &w in &succ[v] { pred[w].push(v); }
    }
    let layers = layer.iter().max().map(|m| m + 1).unwrap_or(1);
    let mut rows: Vec<Vec<usize>> = vec![vec![]; layers];
    for v in 0..total { rows[layer[v]].push(v); }
    // Ordre dans chaque couche : barycentre des voisins (descente, remontée, descente).
    let mut order = vec![0.0f64; total];
    let renumber = |rows: &Vec<Vec<usize>>, order: &mut Vec<f64>| for row in rows { for (i, v) in row.iter().enumerate() { order[*v] = i as f64; } };
    renumber(&rows, &mut order);
    let sweep = |rows: &mut Vec<Vec<usize>>, order: &mut Vec<f64>, r: usize, from: &Vec<Vec<usize>>| {
        let keys: HashMap<usize, f64> = rows[r].iter().map(|v| {
            let ns = &from[*v];
            (*v, if ns.is_empty() { order[*v] } else { ns.iter().map(|u| order[*u]).sum::<f64>() / ns.len() as f64 })
        }).collect();
        rows[r].sort_by(|a, b| keys[a].partial_cmp(&keys[b]).unwrap_or(std::cmp::Ordering::Equal));
        for (i, v) in rows[r].iter().enumerate() { order[*v] = i as f64; }
    };
    for r in 1..layers { sweep(&mut rows, &mut order, r, &pred); }
    for r in (0..layers.saturating_sub(1)).rev() { sweep(&mut rows, &mut order, r, &succ); }
    for r in 1..layers { sweep(&mut rows, &mut order, r, &pred); }
    // Position sur l'axe transversal : centre de chaque nœud, au plus près de ses voisins, sans chevauchement.
    let gap = |a: usize, b: usize| if a >= n || b >= n { DUMMY_GAP } else { gap_cross };
    let mut center = vec![0.0f64; total];
    let place = |row: &Vec<usize>, wanted: &dyn Fn(usize) -> Option<f64>, center: &mut Vec<f64>| {
        let mut prev: Option<usize> = None;
        let mut placed = vec![];
        for &v in row {
            let want = wanted(v).unwrap_or(center[v]);
            let min = prev.map(|u| center[u] + cross[u] / 2.0 + gap(u, v) + cross[v] / 2.0).unwrap_or(f64::MIN);
            center[v] = want.max(min);
            placed.push((v, want));
            prev = Some(v);
        }
        // Recentrer la couche sur ce qu'elle visait (le tassement la pousse à droite).
        let shift = placed.iter().map(|(v, w)| w - center[*v]).sum::<f64>() / placed.len().max(1) as f64;
        let shift = shift.min(0.0);
        for (v, _) in placed { center[v] += shift; }
    };
    for row in &rows {
        let mut x = 0.0;
        for &v in row {
            center[v] = x + cross[v] / 2.0;
            x += cross[v] + gap_cross;
        }
    }
    let mean = |ns: &Vec<usize>, c: &Vec<f64>| if ns.is_empty() { None } else { Some(ns.iter().map(|u| c[*u]).sum::<f64>() / ns.len() as f64) };
    for _ in 0..2 {
        for r in 1..layers { let snapshot = center.clone(); place(&rows[r], &|v| mean(&pred[v], &snapshot), &mut center); }
        for r in (0..layers.saturating_sub(1)).rev() { let snapshot = center.clone(); place(&rows[r], &|v| mean(&succ[v], &snapshot), &mut center); }
    }
    for r in 1..layers { let snapshot = center.clone(); place(&rows[r], &|v| mean(&pred[v], &snapshot), &mut center); }
    let left = (0..total).map(|v| center[v] - cross[v] / 2.0).fold(f64::MAX, f64::min);
    let base_cross = if horizontal { start.1 } else { start.0 };
    // Axe principal : couches successives, chaque forme centrée dans sa couche.
    let depth: Vec<f64> = rows.iter().map(|row| row.iter().filter(|v| **v < n).map(|v| split(out[&free[*v].id].1).0).fold(0.0, f64::max)).collect();
    let mut along = vec![0.0f64; layers];
    let mut at = if horizontal { start.0 } else { start.1 };
    for r in 0..layers {
        along[r] = at;
        at += depth[r] + gap_main;
    }
    let xy = |main: f64, cr: f64| if horizontal { (main, cr) } else { (cr, main) };
    for v in 0..n {
        let s = out[&free[v].id].1;
        let (m, c) = split(s);
        let r = layer[v];
        let pos = xy(along[r] + (depth[r] - m) / 2.0, base_cross + center[v] - left - c / 2.0);
        out.insert(free[v].id.clone(), (pos, s));
    }
    for (a, b, dummies) in chains {
        // Deux points par couche traversée (entrée et sortie de couche) : le lien suit son couloir
        // et ne tourne qu'entre les couches.
        let points = dummies
            .iter()
            .flat_map(|d| {
                let (r, c) = (layer[*d], base_cross + center[*d] - left);
                [xy(along[r], c), xy(along[r] + depth[r], c)]
            })
            .collect();
        bends.push(Bend { parent: parent.map(str::to_string), from: free[a].id.clone(), to: free[b].id.clone(), points });
    }
}

const DUMMY: f64 = 20.0;
const DUMMY_GAP: f64 = 30.0;

// --- Écriture ----------------------------------------------------------------------------------

fn r(v: f64) -> String { let x = (v * 100.0).round() / 100.0; if x.fract() == 0.0 { format!("{}", x as i64) } else { x.to_string() } }

/// Schéma → `<mxGraphModel>` ; titre de page éventuel.
pub fn to_model(schema: &Value) -> anyhow::Result<(String, Option<String>)> {
    let p = parse(schema)?;
    let mut geo = Geo::new();
    let mut bends = vec![];
    layout(None, &p, &mut geo, &mut bends)?;
    // Position absolue d'un conteneur (somme des positions de ses ancêtres).
    let absolute = |id: Option<&str>| -> (f64, f64) {
        let (mut x, mut y) = (0.0, 0.0);
        let mut cur = id.map(str::to_string);
        while let Some(c) = cur {
            let ((cx, cy), _) = geo[&c];
            x += cx;
            y += cy;
            cur = p.shapes.iter().find(|s| s.id == c).and_then(|s| s.inside.clone());
        }
        (x, y)
    };
    // Représentant d'une forme dans un conteneur donné.
    let owner_in = |id: &str, parent: Option<&str>| -> Option<String> {
        let mut cur = Some(id.to_string());
        while let Some(c) = cur {
            let shape = p.shapes.iter().find(|s| s.id == c)?;
            if shape.inside.as_deref() == parent { return Some(c); }
            cur = shape.inside.clone();
        }
        None
    };
    let mut cells = String::from(r#"<mxCell id="0"/><mxCell id="1" parent="0"/>"#);
    let depth = |s: &Shape| {
        let mut d = 0;
        let mut cur = s.inside.clone();
        while let Some(c) = cur {
            d += 1;
            cur = p.shapes.iter().find(|x| x.id == c).and_then(|x| x.inside.clone());
        }
        d
    };
    let mut ordered: Vec<&Shape> = p.shapes.iter().collect();
    ordered.sort_by_key(|s| depth(s));
    for s in ordered {
        let ((x, y), (w, h)) = geo[&s.id];
        let geometry = format!(r#"<mxGeometry x="{}" y="{}" width="{}" height="{}" as="geometry"/>"#, r(x), r(y), r(w), r(h));
        let parent = escape(s.inside.as_deref().unwrap_or("1"));
        if s.link.is_some() || s.tooltip.is_some() {
            cells.push_str(&format!(
                r#"<UserObject label="{}" id="{}"{}{}><mxCell style="{}" vertex="1" parent="{parent}">{geometry}</mxCell></UserObject>"#,
                escape(&s.label), escape(&s.id),
                s.link.as_ref().map(|l| format!(r#" link="{}""#, escape(l))).unwrap_or_default(),
                s.tooltip.as_ref().map(|t| format!(r#" tooltip="{}""#, escape(t))).unwrap_or_default(),
                escape(&s.style)
            ));
        } else {
            cells.push_str(&format!(r#"<mxCell id="{}" value="{}" style="{}" vertex="1" parent="{parent}">{geometry}</mxCell>"#, escape(&s.id), escape(&s.label), escape(&s.style)));
        }
    }
    for l in &p.links {
        let mut auto_points = vec![];
        if l.points.is_empty() {
            if let Some(b) = bends.iter().find(|b| owner_in(&l.from, b.parent.as_deref()).as_deref() == Some(b.from.as_str()) && owner_in(&l.to, b.parent.as_deref()).as_deref() == Some(b.to.as_str())) {
                let (ox, oy) = absolute(b.parent.as_deref());
                auto_points = b.points.iter().map(|(x, y)| (x + ox, y + oy)).collect();
            }
        }
        let all = if l.points.is_empty() { &auto_points } else { &l.points };
        let points = if all.is_empty() {
            String::new()
        } else {
            format!(r#"<Array as="points">{}</Array>"#, all.iter().map(|(x, y)| format!(r#"<mxPoint x="{}" y="{}"/>"#, r(*x), r(*y))).collect::<String>())
        };
        cells.push_str(&format!(
            r#"<mxCell id="{}" value="{}" style="{}" edge="1" parent="1" source="{}" target="{}"><mxGeometry relative="1" as="geometry">{points}</mxGeometry></mxCell>"#,
            escape(&l.id), escape(&l.label), escape(&l.style), escape(&l.from), escape(&l.to)
        ));
    }
    let page = p.page.unwrap_or(Value::Null);
    let width = page["largeur"].as_f64().unwrap_or(1169.0);
    let height = page["hauteur"].as_f64().unwrap_or(827.0);
    let grid = if page["grille"].as_bool() == Some(false) { 0 } else { 1 };
    let background = match page["fond"].as_str() { Some(c) => format!(r#" background="{}""#, hex_color(c, "Page")?), None => String::new() };
    let model = format!(
        r#"<mxGraphModel dx="1000" dy="600" grid="{grid}" gridSize="10" guides="1" tooltips="1" connect="1" arrows="1" fold="1" page="1" pageScale="1" pageWidth="{}" pageHeight="{}"{background} math="0" shadow="0"><root>{cells}</root></mxGraphModel>"#,
        r(width), r(height)
    );
    Ok((model, p.title))
}

/// Schéma → fichier draw.io d'une page.
pub fn to_mxfile(schema: &Value) -> anyhow::Result<String> {
    let (model, title) = to_model(schema)?;
    Ok(format!(
        r#"<mxfile host="Ocekour"><diagram id="{}" name="{}">{model}</diagram></mxfile>"#,
        &uuid::Uuid::new_v4().simple().to_string()[..20],
        escape(title.as_deref().unwrap_or("Page-1"))
    ))
}

/// Remplace la première page d'un fichier draw.io (les autres pages sont gardées).
pub fn replace_first_page(file: &str, schema: &Value) -> anyhow::Result<String> {
    static FIRST: Lazy<Regex> = Lazy::new(|| Regex::new(r"(<diagram\b[^>]*>)[\s\S]*?(</diagram>)").unwrap());
    static NAME: Lazy<Regex> = Lazy::new(|| Regex::new(r#"\bname="[^"]*""#).unwrap());
    let (model, title) = to_model(schema)?;
    let Some(c) = FIRST.captures(file) else { return to_mxfile(schema) };
    let open = match &title {
        Some(t) => NAME.replace(&c[1], regex::NoExpand(&format!(r#"name="{}""#, escape(t)))).into_owned(),
        None => c[1].to_string(),
    };
    let m = c.get(0).unwrap();
    Ok(format!("{}{open}{model}{}{}", &file[..m.start()], &c[2], &file[m.end()..]))
}

// --- Diagramme → schéma ------------------------------------------------------------------------

fn attrs(tag: &str) -> Vec<(String, String)> {
    static ATTR: Lazy<Regex> = Lazy::new(|| Regex::new(r#"([\w:.-]+)="([^"]*)""#).unwrap());
    ATTR.captures_iter(tag).map(|c| (c[1].to_string(), unescape(&c[2]))).collect()
}

fn get(a: &[(String, String)], k: &str) -> Option<String> { a.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()) }

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&#xa;", "\n").replace("&#10;", "\n").replace("&amp;", "&")
}

/// Texte d'un libellé draw.io (souvent du HTML) : balises retirées, retours à la ligne gardés.
pub fn plain(label: &str) -> String {
    static BREAK: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)<br\s*/?>|</div>\s*<div[^>]*>|</p>\s*<p[^>]*>|<hr[^>]*>").unwrap());
    static TAGS: Lazy<Regex> = Lazy::new(|| Regex::new(r"<[^>]+>").unwrap());
    let broken = BREAK.replace_all(label, "\n");
    let text = TAGS.replace_all(&broken, "");
    unescape(&text.replace("&nbsp;", " ")).lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

/// Le libellé perd-il quelque chose en texte simple (mise en forme HTML) ?
fn rich(label: &str) -> bool {
    static FORMAT: Lazy<Regex> = Lazy::new(|| Regex::new(r"(?i)<(b|i|u|font|span|table|ul|ol|a|strong|em|hr|h\d)\b").unwrap());
    FORMAT.is_match(label)
}

fn num(a: &[(String, String)], k: &str) -> Value {
    get(a, k).and_then(|s| s.parse::<f64>().ok()).map(|f| json!((f * 100.0).round() / 100.0)).unwrap_or(json!(0))
}

/// Fichier draw.io (décompressé) → schéma de la première page, avec ce que le schéma ne décrit pas.
pub fn from_mxfile(file: &str) -> Value {
    static DIAGRAM: Lazy<Regex> = Lazy::new(|| Regex::new(r"<diagram\b([^>]*)>([\s\S]*?)</diagram>").unwrap());
    static CELL: Lazy<Regex> = Lazy::new(|| Regex::new(r#"<(mxCell|UserObject|object)\b((?:[^>"]|"[^"]*")*?)(/?)>"#).unwrap());
    static GEO: Lazy<Regex> = Lazy::new(|| Regex::new(r#"^\s*<mxGeometry\b((?:[^>"]|"[^"]*")*?)(/?)>"#).unwrap());
    static POINT: Lazy<Regex> = Lazy::new(|| Regex::new(r#"<mxPoint\b((?:[^>"]|"[^"]*")*)/>"#).unwrap());
    let pages: Vec<regex::Captures> = DIAGRAM.captures_iter(file).collect();
    let mut warnings = vec![];
    if pages.len() > 1 {
        warnings.push(format!("Le diagramme a {} pages : seule la première est décrite (les autres sont gardées si vous la modifiez).", pages.len()));
    }
    let Some(first) = pages.first() else { return json!({ "formes": [], "liens": [] }) };
    let title = get(&attrs(&first[1]), "name");
    let body = &first[2];
    let mut shapes = vec![];
    let mut links = vec![];
    let mut wrapper: Option<Vec<(String, String)>> = None;
    let mut layers = 0;
    let mut extra_props = false;
    for c in CELL.captures_iter(body) {
        let a = attrs(&c[2]);
        if &c[1] != "mxCell" {
            if a.iter().any(|(k, _)| !["id", "label", "link", "tooltip", "placeholders"].contains(&k.as_str())) { extra_props = true; }
            wrapper = Some(a);
            continue;
        }
        let w = wrapper.take();
        let (id, value) = match (&w, get(&a, "id")) {
            (Some(o), None) => (get(o, "id").unwrap_or_default(), get(o, "label").unwrap_or_default()),
            (_, id) => (id.unwrap_or_default(), get(&a, "value").unwrap_or_default()),
        };
        let parent = get(&a, "parent").unwrap_or_default();
        let after = &body[c.get(0).unwrap().end()..];
        let (geo, geo_body) = match GEO.captures(after) {
            Some(g) if &g[2] != "/" => {
                let rest = &after[g.get(0).unwrap().end()..];
                (attrs(&g[1]), rest.split("</mxGeometry>").next().unwrap_or_default().to_string())
            }
            Some(g) => (attrs(&g[1]), String::new()),
            None => (vec![], String::new()),
        };
        let html = rich(&value);
        let text = if html { value.clone() } else { plain(&value) };
        if get(&a, "vertex").as_deref() == Some("1") {
            let mut f = Map::new();
            f.insert("id".into(), json!(id));
            f.insert("texte".into(), json!(text));
            if html { f.insert("html".into(), json!(true)); }
            if parent != "1" && !parent.is_empty() { f.insert("dans".into(), json!(parent)); }
            for (k, g) in [("x", "x"), ("y", "y"), ("largeur", "width"), ("hauteur", "height")] { f.insert(k.into(), num(&geo, g)); }
            f.insert("style".into(), json!(get(&a, "style").unwrap_or_default()));
            if let Some(o) = &w {
                if let Some(l) = get(o, "link") { f.insert("lien".into(), json!(l)); }
                if let Some(t) = get(o, "tooltip") { f.insert("infobulle".into(), json!(t)); }
            }
            shapes.push(Value::Object(f));
        } else if get(&a, "edge").as_deref() == Some("1") {
            match (get(&a, "source"), get(&a, "target")) {
                (Some(s), Some(t)) => {
                    let points: Vec<Value> = geo_body
                        .split("<Array as=\"points\">")
                        .nth(1)
                        .map(|p| POINT.captures_iter(p.split("</Array>").next().unwrap_or_default()).map(|m| { let pa = attrs(&m[1]); json!([num(&pa, "x"), num(&pa, "y")]) }).collect())
                        .unwrap_or_default();
                    links.push(crate::obj! {
                        "id" => id, "de" => s, "vers" => t,
                        "texte" => Some(text).filter(|t| !t.is_empty()), "html" => if html { Some(true) } else { None },
                        "style" => get(&a, "style").unwrap_or_default(),
                        "points" => if points.is_empty() { None } else { Some(points) },
                    });
                }
                _ => warnings.push(format!("Le lien « {id} » n'est pas relié à deux formes : il n'est pas décrit (utilisez xml pour le garder).")),
            }
        } else if parent == "0" {
            layers += 1;
        }
    }
    if extra_props { warnings.push("Certaines formes ont des propriétés draw.io personnalisées que le schéma ne décrit pas : utilisez xml pour les garder.".into()); }
    if layers > 1 { warnings.push(format!("Le diagramme a {layers} calques : le schéma les fusionne (utilisez xml pour les garder).")); }
    let ids: HashSet<String> = shapes.iter().filter_map(|s| s["id"].as_str().map(str::to_string)).collect();
    for s in shapes.iter_mut() {
        if s["dans"].as_str().is_some_and(|p| !ids.contains(p)) { s.as_object_mut().unwrap().remove("dans"); }
    }
    let links: Vec<Value> = links.into_iter().filter(|l| ids.contains(l["de"].as_str().unwrap_or_default()) && ids.contains(l["vers"].as_str().unwrap_or_default())).collect();
    crate::obj! {
        "titre" => title, "formes" => shapes, "liens" => links,
        "avertissements" => if warnings.is_empty() { None } else { Some(warnings) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::drawio::normalize_mxfile;

    fn geo(file: &str, id: &str) -> (f64, f64, f64, f64) {
        let schema = from_mxfile(file);
        let f = schema["formes"].as_array().unwrap().iter().find(|f| f["id"] == json!(id)).unwrap_or_else(|| panic!("{id} absent")).clone();
        (f["x"].as_f64().unwrap(), f["y"].as_f64().unwrap(), f["largeur"].as_f64().unwrap(), f["hauteur"].as_f64().unwrap())
    }

    fn style_of(file: &str, id: &str) -> String {
        from_mxfile(file)["formes"].as_array().unwrap().iter().chain(from_mxfile(file)["liens"].as_array().unwrap().iter()).find(|f| f["id"] == json!(id)).unwrap()["style"].as_str().unwrap().to_string()
    }

    #[test]
    fn exemples_du_guide_valides() {
        for (title, schema) in examples() {
            let file = to_mxfile(&schema).unwrap_or_else(|e| panic!("{title} : {e}"));
            assert_eq!(normalize_mxfile(&file).unwrap(), file, "{title}");
        }
        let g = guide();
        assert_eq!(g["formes"].as_object().unwrap().len(), SHAPES.len());
        assert!(g["forme"]["aDroiteDe, aGaucheDe, sous, auDessusDe"].is_string());
        assert_eq!(g["exemples"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn placement_automatique_conteneurs() {
        let schema = json!({
            "formes": [
                { "id": "client", "texte": "Client", "forme": "acteur" },
                { "id": "api", "texte": "API Paiement\n(Spring)", "couleur": "bleu", "dans": "si" },
                { "id": "bdd", "texte": "Base & index", "forme": "cylindre", "dans": "si" },
                { "id": "si", "texte": "Système d'information" },
                { "id": "banque", "texte": "Banque", "forme": "nuage" },
            ],
            "liens": [
                { "de": "client", "vers": "api", "texte": "paie" },
                { "de": "api", "vers": "bdd", "trait": "pointilles" },
                { "de": "api", "vers": "banque", "fleche": "double" },
            ],
        });
        let file = to_mxfile(&schema).unwrap();
        assert!(file.contains(r#"value="API Paiement&lt;br&gt;(Spring)""#), "{file}");
        assert!(file.contains(r#"value="Base &amp;amp; index""#), "{file}");
        assert!(style_of(&file, "si").contains("swimlane"), "« si » contient des formes : conteneur");
        let (client, si, banque) = (geo(&file, "client"), geo(&file, "si"), geo(&file, "banque"));
        assert!(client.1 + client.3 <= si.1 && si.1 + si.3 <= banque.1, "{client:?} {si:?} {banque:?}");
        let (api, bdd) = (geo(&file, "api"), geo(&file, "bdd"));
        assert!(api.1 >= 30.0 && api.1 + api.3 <= bdd.1 && bdd.0 + bdd.2 <= si.2 && bdd.1 + bdd.3 <= si.3, "{api:?} {bdd:?} {si:?}");
        // Relu, puis renvoyé avec une forme de plus : l'existant ne bouge pas, la nouvelle va dessous.
        let mut edited = from_mxfile(&file);
        edited["formes"].as_array_mut().unwrap().push(json!({ "id": "audit", "texte": "Audit" }));
        edited["liens"].as_array_mut().unwrap().push(json!({ "de": "banque", "vers": "audit" }));
        let again = to_mxfile(&edited).unwrap();
        for id in ["client", "si", "api", "bdd", "banque"] {
            assert_eq!(geo(&again, id), geo(&file, id), "{id}");
            assert_eq!(style_of(&again, id), style_of(&file, id), "{id}");
        }
        assert!(geo(&again, "audit").1 >= banque.1 + banque.3);
    }

    #[test]
    fn placement_exact_et_relatif() {
        let file = to_mxfile(&json!({
            "formes": [
                { "id": "a", "texte": "A", "x": 100, "y": 200, "largeur": 120, "hauteur": 50 },
                { "id": "b", "texte": "B", "aDroiteDe": "a", "ecart": 30, "largeur": 80, "hauteur": 30 },
                { "id": "c", "texte": "C", "sous": "b", "aligner": "debut", "largeur": 100, "hauteur": 40 },
                { "id": "d", "texte": "D", "auDessusDe": "a", "aligner": "fin", "ecart": 10, "largeur": 60, "hauteur": 20 },
                { "id": "e", "texte": "E", "aGaucheDe": "a", "largeur": 50, "hauteur": 50 },
            ],
        })).unwrap();
        assert_eq!(geo(&file, "a"), (100.0, 200.0, 120.0, 50.0));
        assert_eq!(geo(&file, "b"), (250.0, 210.0, 80.0, 30.0));
        assert_eq!(geo(&file, "c"), (250.0, 280.0, 100.0, 40.0));
        assert_eq!(geo(&file, "d"), (160.0, 170.0, 60.0, 20.0));
        assert_eq!(geo(&file, "e"), (10.0, 200.0, 50.0, 50.0));
        let err = |v: Value| to_mxfile(&v).unwrap_err().to_string();
        assert!(err(json!({ "formes": [{ "id": "a", "sous": "b" }, { "id": "b", "sous": "a" }] })).contains("en boucle"));
        assert!(err(json!({ "formes": [{ "id": "a", "x": 1 }] })).contains("x et y ensemble"));
        assert!(err(json!({ "formes": [{ "id": "a", "x": 1, "y": 1, "sous": "b" }, { "id": "b" }] })).contains("un seul placement"));
        assert!(err(json!({ "formes": [{ "id": "k" }, { "id": "a", "dans": "k" }, { "id": "b", "sous": "a" }] })).contains("même conteneur"));
    }

    #[test]
    fn mise_en_forme_detaillee() {
        let file = to_mxfile(&json!({
            "page": { "fond": "#fafafa", "grille": false, "largeur": 2000 },
            "formes": [
                { "id": "a", "texte": "Gras", "remplissage": "#112233", "contour": "aucun", "degrade": "blanc", "texteCouleur": "#ffffff", "police": "Courier New", "taillePolice": 16, "gras": true, "italique": true, "epaisseur": 3, "pointilles": true, "arrondi": true, "ombre": true, "opacite": 80, "rotation": 15, "alignement": "gauche", "alignementVertical": "haut", "positionTexte": "dessous", "lien": "https://wiki", "infobulle": "Aide" },
                { "id": "b", "texte": "<b>riche</b><ul><li>x</li></ul>", "html": true, "forme": "mxgraph.aws4.lambda_function" },
                { "id": "c", "texte": "logo", "image": "https://x/logo.png" },
                { "id": "d", "texte": "Commande\n+ id : UUID\n--\n+ payer()", "forme": "classe" },
                { "id": "e", "texte": "brut", "style": "shape=hexagon;fillColor=#123456;" },
                { "id": "f", "texte": "complété", "forme": "nuage", "style": "sketch=1;" },
            ],
            "liens": [
                { "de": "a", "vers": "b", "trace": "courbe", "debut": "losangeVide", "fin": "blocVide", "couleur": "rouge", "epaisseur": 2, "sortie": "droite", "entree": [0, 0.25], "points": [[300, 40], [320.5, 80]], "gras": true },
                { "de": "b", "vers": "c", "trace": "entite", "debut": "erUn", "fin": "erZeroOuPlusieurs" },
                { "de": "c", "vers": "d", "style": "endArrow=open;" },
            ],
        })).unwrap();
        assert_eq!(normalize_mxfile(&file).unwrap(), file);
        let a = style_of(&file, "a");
        for k in ["fillColor=#112233;", "strokeColor=none;", "gradientColor=#ffffff;", "fontColor=#ffffff;", "fontFamily=Courier New;", "fontSize=16;", "fontStyle=3;", "strokeWidth=3;", "dashed=1;", "rounded=1;", "shadow=1;", "opacity=80;", "rotation=15;", "align=left;", "verticalAlign=top;", "verticalLabelPosition=bottom;"] {
            assert!(a.contains(k), "{k} absent de {a}");
        }
        assert!(file.contains(r#"<UserObject label="Gras" id="a" link="https://wiki" tooltip="Aide">"#), "{file}");
        assert!(file.contains(r##"background="#fafafa""##) && file.contains(r#"grid="0""#) && file.contains(r#"pageWidth="2000""#));
        assert!(style_of(&file, "b").starts_with("shape=mxgraph.aws4.lambda_function;"));
        assert!(file.contains(r#"value="&lt;b&gt;riche&lt;/b&gt;&lt;ul&gt;"#), "HTML gardé tel quel");
        assert!(style_of(&file, "c").contains("shape=image;") && style_of(&file, "c").contains("image=https://x/logo.png;"));
        assert!(file.contains("&lt;b&gt;Commande&lt;/b&gt;") && file.contains("&lt;hr"), "classe UML");
        assert_eq!(style_of(&file, "e"), "shape=hexagon;fillColor=#123456;");
        assert!(style_of(&file, "f").starts_with("ellipse;shape=cloud;") && style_of(&file, "f").contains("sketch=1;"));
        let l1 = style_of(&file, "l1");
        for k in ["curved=1;", "startArrow=diamond;startFill=0;", "endArrow=block;endFill=0;", "strokeColor=#f8cecc;", "strokeWidth=2;", "exitX=1;exitY=0.5;", "entryX=0;entryY=0.25;", "fontStyle=1;"] {
            assert!(l1.contains(k), "{k} absent de {l1}");
        }
        assert!(style_of(&file, "l2").contains("edgeStyle=entityRelationEdgeStyle;") && style_of(&file, "l2").contains("endArrow=ERzeroToMany;"));
        assert_eq!(style_of(&file, "l3"), "endArrow=open;");
        // Relecture : lien, infobulle, HTML et points de passage repris.
        let back = from_mxfile(&file);
        let a_back = &back["formes"][0];
        assert_eq!((a_back["lien"].as_str(), a_back["infobulle"].as_str()), (Some("https://wiki"), Some("Aide")));
        assert_eq!(back["formes"][1]["html"], json!(true));
        assert_eq!(back["liens"][0]["points"], json!([[300.0, 40.0], [320.5, 80.0]]));
        let again = to_mxfile(&back).unwrap();
        assert_eq!(from_mxfile(&again), back, "relu puis réécrit : identique");
    }

    #[test]
    fn accroches_des_formes_orientees() {
        let file = to_mxfile(&json!({
            "formes": [{ "id": "a", "x": 0, "y": 0 }, { "id": "k", "forme": "file", "x": 0, "y": 200 }],
            "liens": [{ "de": "a", "vers": "k", "sortie": "bas", "entree": "haut" }],
        })).unwrap();
        // « haut » d'un cylindre couché (direction=south) = côté gauche dans son repère.
        let l = style_of(&file, "l1");
        assert!(l.contains("exitX=0.5;exitY=1;") && l.contains("entryX=0;entryY=0.5;"), "{l}");
        for (side, style, want) in [((1.0, 0.5), "direction=north;", (0.5, 1.0)), ((0.0, 0.5), "direction=west;", (1.0, 0.5)), ((0.5, 1.0), "", (0.5, 1.0))] {
            assert_eq!(unrotate(side, style), want, "{style}");
        }
    }

    #[test]
    fn erreurs_explicites() {
        let err = |v: Value| to_mxfile(&v).unwrap_err().to_string();
        assert!(err(json!({ "formes": [] })).contains("au moins une forme"));
        assert!(err(json!({ "formes": [{ "id": "a", "forme": "étoile" }] })).contains("Formes : rectangle, arrondi"));
        assert!(err(json!({ "formes": [{ "id": "a", "couleur": "rose" }] })).contains("couleur « rose » inconnue"));
        assert!(err(json!({ "formes": [{ "id": "a" }], "liens": [{ "de": "a", "vers": "z" }] })).contains("« z » n'est pas l'id"));
        assert!(err(json!({ "formes": [{ "id": "a" }], "liens": [{ "de": "a", "vers": "a", "fin": "pointe" }] })).contains("Flèches : aucune, classique"));
        assert!(err(json!({ "formes": [{ "id": "a" }], "liens": [{ "de": "a", "vers": "a", "trace": "zigzag" }] })).contains("Tracés : orthogonal"));
        assert!(err(json!({ "formes": [{ "id": "a" }, { "id": "a" }] })).contains("Deux formes"));
        assert!(err(json!({ "formes": [{ "id": "a", "dans": "b" }, { "id": "b", "dans": "a" }] })).contains("en boucle"));
        assert!(err(json!({ "formes": [{ "id": "a", "colour": "bleu" }] })).contains("Forme 1 : clé « colour » inconnue. Clés : id, texte"));
        assert!(err(json!({ "formes": [{ "id": "a" }], "liens": [{ "de": "a", "vers": "a", "arrow": "x" }] })).contains("Lien 1 : clé « arrow »"));
        let h = to_mxfile(&json!({ "sens": "horizontal", "formes": [{ "id": "a" }, { "id": "b" }], "liens": [{ "de": "a", "vers": "b" }, { "de": "b", "vers": "a" }] })).unwrap();
        let (a, b) = (geo(&h, "a"), geo(&h, "b"));
        assert!(a.0 + a.2 <= b.0 && a.1 == b.1, "cycle en horizontal : {a:?} {b:?}");
    }

    #[test]
    fn diagramme_dessine_dans_drawio() {
        let file = r#"<mxfile><diagram name="Vue" id="d1"><mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/><mxCell id="a" value="&lt;div&gt;Front&lt;/div&gt;&lt;div&gt;Angular&lt;/div&gt;" style="rounded=1;" vertex="1" parent="1"><mxGeometry x="10.5" y="20" width="120" height="60" as="geometry"/></mxCell><UserObject label="Back" lien="https://x" id="b"><mxCell style="shape=hexagon;" vertex="1" parent="1"><mxGeometry x="200" y="20" width="120" height="60" as="geometry"/></mxCell></UserObject><mxCell id="e" edge="1" parent="1" source="a" target="b"><mxGeometry relative="1" as="geometry"/></mxCell><mxCell id="f" edge="1" parent="1" source="a"><mxGeometry relative="1" as="geometry"/></mxCell></root></mxGraphModel></diagram><diagram name="Autre" id="d2"><mxGraphModel><root/></mxGraphModel></diagram></mxfile>"#;
        let s = from_mxfile(file);
        assert_eq!(s["formes"][0], json!({ "id": "a", "texte": "Front\nAngular", "x": 10.5, "y": 20.0, "largeur": 120.0, "hauteur": 60.0, "style": "rounded=1;" }));
        assert_eq!((s["formes"][1]["id"].as_str(), s["formes"][1]["texte"].as_str()), (Some("b"), Some("Back")));
        assert_eq!(s["liens"].as_array().unwrap().len(), 1);
        let w = s["avertissements"].to_string();
        assert!(w.contains("2 pages") && w.contains("personnalisées") && w.contains("« f »"), "{w}");
        let replaced = replace_first_page(file, &s).unwrap();
        assert!(replaced.contains(r#"<diagram name="Autre" id="d2">"#) && replaced.contains(r#"<diagram name="Vue" id="d1">"#), "{replaced}");
        assert!(replaced.contains(r#"style="shape=hexagon;""#));
    }
}

/// Exporte les exemples du guide en fichiers draw.io (`OCEKOUR_DRAWIO_OUT=dossier cargo test
/// -p ocekour-core --lib exporter_exemples -- --ignored`), pour les ouvrir dans draw.io.
#[cfg(test)]
#[test]
#[ignore]
fn exporter_exemples() {
    let dir = std::path::PathBuf::from(std::env::var("OCEKOUR_DRAWIO_OUT").expect("OCEKOUR_DRAWIO_OUT"));
    std::fs::create_dir_all(&dir).unwrap();
    for (i, (_, schema)) in examples().into_iter().enumerate() {
        std::fs::write(dir.join(format!("exemple-{}.drawio", i + 1)), to_mxfile(&schema).unwrap()).unwrap();
    }
    // Diagramme existant, puis modifié par schéma (une forme et un lien ajoutés).
    let before = format!(r#"<mxfile><diagram id="p1" name="Vue">{}</diagram></mxfile>"#, crate::testing::fake_services::FAKE_DRAWIO_MODEL);
    let mut schema = from_mxfile(&before);
    schema["formes"].as_array_mut().unwrap().push(json!({ "id": "bdd", "texte": "PostgreSQL", "forme": "cylindre", "aDroiteDe": "api", "ecart": 60, "couleur": "vert" }));
    schema["liens"].as_array_mut().unwrap().push(json!({ "de": "api", "vers": "bdd", "trait": "pointilles" }));
    std::fs::write(dir.join("archi-avant.drawio"), &before).unwrap();
    std::fs::write(dir.join("archi-apres.drawio"), replace_first_page(&before, &schema).unwrap()).unwrap();
}
