//! Diagrammes draw.io dans Confluence Data Center (application « draw.io for Confluence »), et
//! conservation des macros quand une page est modifiée en Markdown.
//!
//! Dans le format de stockage, un diagramme est une macro `drawio` (croquis : `drawio-sketch` ;
//! diagramme d'une autre page : `inc-drawio`) dont le paramètre `diagramName` nomme une pièce
//! jointe de la page : le fichier draw.io (`<mxfile>`, type `application/vnd.jgraph.mxfile`), sans
//! extension, et son aperçu `<nom>.png`. Le paramètre `revision` est la version de la pièce jointe
//! affichée.
//!
//! Lu en Markdown, chaque élément que le Markdown ne sait pas représenter (diagramme, macro sans
//! texte, image) devient un marqueur `⟦n · description⟧`. À l'écriture, chaque marqueur est
//! remplacé par l'élément d'origine, à l'identique. Un marqueur absent du nouveau contenu est une
//! erreur, sauf retrait demandé : modifier le texte d'une page ne supprime jamais un diagramme.

use super::http::ServiceHttp;
use super::markup::markdown_to_storage;
use super::s;
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub const MEDIA_TYPE: &str = "application/vnd.jgraph.mxfile";
pub const DIAGRAM_MACROS: [&str; 3] = ["drawio", "drawio-sketch", "inc-drawio"];

// --- Macros du format de stockage --------------------------------------------------------------

/// Macro du format de stockage : position (octets) dans la page, nom, profondeur d'imbrication.
#[derive(Debug, Clone, PartialEq)]
pub struct MacroSpan {
    pub start: usize,
    pub end: usize,
    pub name: String,
}

fn cdata_ranges(s: &str) -> Vec<(usize, usize)> {
    static CD: Lazy<Regex> = Lazy::new(|| Regex::new(r"<!\[CDATA\[[\s\S]*?\]\]>").unwrap());
    CD.find_iter(s).map(|m| (m.start(), m.end())).collect()
}

/// Macros (`ac:structured-macro`), imbriquées comprises, dans l'ordre du document. Les balises
/// à l'intérieur d'un bloc CDATA (code affiché) sont ignorées.
pub fn macro_spans(s: &str) -> Vec<MacroSpan> {
    static TAG: Lazy<Regex> = Lazy::new(|| Regex::new(r#"<ac:structured-macro\b((?:[^>"]|"[^"]*")*?)(/?)>|</ac:structured-macro\s*>"#).unwrap());
    let cdata = cdata_ranges(s);
    let mut stack: Vec<(usize, String)> = vec![];
    let mut out = vec![];
    for c in TAG.captures_iter(s) {
        let m = c.get(0).unwrap();
        if cdata.iter().any(|(a, b)| m.start() >= *a && m.start() < *b) { continue; }
        if m.as_str().starts_with("</") {
            if let Some((start, name)) = stack.pop() { out.push(MacroSpan { start, end: m.end(), name }); }
        } else {
            let name = attr(&c[1], "ac:name");
            if &c[2] == "/" { out.push(MacroSpan { start: m.start(), end: m.end(), name }); } else { stack.push((m.start(), name)); }
        }
    }
    out.sort_by_key(|m| m.start);
    out
}

fn attr(tag: &str, name: &str) -> String {
    Regex::new(&format!(r#"{}="([^"]*)""#, regex::escape(name))).unwrap().captures(tag).map(|c| unescape(&c[1])).unwrap_or_default()
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&amp;", "&")
}

pub fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }

/// Paramètre d'une macro (premier niveau : pas ceux des macros imbriquées).
pub fn param(xml: &str, name: &str) -> Option<String> {
    let re = Regex::new(&format!(r#"<ac:parameter\s+ac:name="{}"\s*(?:/>|>([\s\S]*?)</ac:parameter>)"#, regex::escape(name))).unwrap();
    re.captures(xml).map(|c| unescape(c.get(1).map(|m| m.as_str()).unwrap_or("")))
}

/// Remplace (ou ajoute) un paramètre d'une macro.
pub fn set_param(xml: &str, name: &str, value: &str) -> String {
    let re = Regex::new(&format!(r#"<ac:parameter\s+ac:name="{}"\s*(?:/>|>[\s\S]*?</ac:parameter>)"#, regex::escape(name))).unwrap();
    let tag = format!(r#"<ac:parameter ac:name="{name}">{}</ac:parameter>"#, escape(value));
    if re.is_match(xml) { return re.replace(xml, regex::NoExpand(&tag)).into_owned(); }
    // Juste après la balise ouvrante de la macro.
    static OPEN: Lazy<Regex> = Lazy::new(|| Regex::new(r#"^<ac:structured-macro\b(?:[^>"]|"[^"]*")*?>"#).unwrap());
    match OPEN.find(xml) {
        Some(m) => format!("{}{tag}{}", &xml[..m.end()], &xml[m.end()..]),
        None => xml.to_string(),
    }
}

// --- Marqueurs ---------------------------------------------------------------------------------

/// Élément conservé à l'identique : numéro du marqueur, description, XML d'origine.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub n: usize,
    pub label: String,
    /// Nom du diagramme draw.io, s'il en est un.
    pub diagram: Option<String>,
    pub xml: String,
}

impl Kept {
    pub fn marker(&self) -> String { format!("⟦{} · {}⟧", self.n, self.label) }
}

fn opaque(xml: &str, name: &str) -> bool {
    // Code : converti en bloc de code ; macros à texte (panneaux, dépliants…) : texte éditable.
    !matches!(name, "code" | "noformat") && !xml.contains("<ac:rich-text-body")
}

fn describe(name: &str, xml: &str) -> (String, Option<String>) {
    let diagram = param(xml, "diagramName").filter(|_| DIAGRAM_MACROS.contains(&name));
    let label = match (name, &diagram) {
        ("drawio", Some(d)) => format!("diagramme draw.io « {d} »"),
        ("drawio-sketch", Some(d)) => format!("croquis draw.io « {d} »"),
        ("inc-drawio", Some(d)) => format!("diagramme draw.io inclus « {d} »"),
        ("image", _) => {
            static FILE: Lazy<Regex> = Lazy::new(|| Regex::new(r#"ri:(?:filename|value)="([^"]*)""#).unwrap());
            format!("image « {} »", FILE.captures(xml).map(|c| unescape(&c[1])).unwrap_or_else(|| "?".into()))
        }
        _ => format!("macro {name}"),
    };
    (label, diagram)
}

/// Page dont les éléments non représentables en Markdown sont remplacés par des marqueurs.
pub struct Protected {
    pub storage: String,
    pub kept: Vec<Kept>,
}

/// Remplace diagrammes, macros sans texte et images par des marqueurs `⟦n · …⟧` (numérotés dans
/// l'ordre du document ; même page → mêmes numéros).
pub fn protect(storage: &str) -> Protected {
    static IMAGE: Lazy<Regex> = Lazy::new(|| Regex::new(r"<ac:image\b(?:[^>/]|/[^>])*(?:/>|>[\s\S]*?</ac:image>)").unwrap());
    let cdata = cdata_ranges(storage);
    let mut spans: Vec<(usize, usize, String)> = vec![];
    for m in macro_spans(storage) {
        let xml = &storage[m.start..m.end];
        if opaque(xml, &m.name) { spans.push((m.start, m.end, m.name)); }
    }
    for m in IMAGE.find_iter(storage) {
        if !cdata.iter().any(|(a, b)| m.start() >= *a && m.start() < *b) { spans.push((m.start(), m.end(), "image".into())); }
    }
    spans.sort_by_key(|s| s.0);
    // Les plus extérieurs seulement (une image dans une macro conservée en fait partie).
    let mut outer: Vec<(usize, usize, String)> = vec![];
    for s in spans {
        if outer.last().is_some_and(|o| s.0 < o.1) { continue; }
        outer.push(s);
    }
    let mut kept = vec![];
    let mut out = String::with_capacity(storage.len());
    let mut at = 0;
    for (i, (start, end, name)) in outer.into_iter().enumerate() {
        let xml = &storage[start..end];
        let (label, diagram) = describe(&name, xml);
        let k = Kept { n: i + 1, label, diagram, xml: xml.to_string() };
        out.push_str(&storage[at..start]);
        let marker = escape(&k.marker());
        if inside_text_block(&storage[..start]) { out.push_str(&marker); } else { out.push_str(&format!("<p>{marker}</p>")); }
        at = end;
        kept.push(k);
    }
    out.push_str(&storage[at..]);
    Protected { storage: out, kept }
}

/// Position à l'intérieur d'un paragraphe ou d'un titre (marqueur en ligne) ?
fn inside_text_block(before: &str) -> bool {
    static OPEN: Lazy<Regex> = Lazy::new(|| Regex::new(r"<(p|h[1-6])(?:\s[^>]*)?>").unwrap());
    static CLOSE: Lazy<Regex> = Lazy::new(|| Regex::new(r"</(p|h[1-6])>").unwrap());
    let open = OPEN.find_iter(before).last().map(|m| m.start());
    let close = CLOSE.find_iter(before).last().map(|m| m.start());
    matches!((open, close), (Some(o), Some(c)) if o > c) || matches!((open, close), (Some(_), None))
}

static MARKER: Lazy<Regex> = Lazy::new(|| Regex::new(r"⟦\s*(\d+)[^⟧]*⟧").unwrap());

/// Le Markdown contient-il des marqueurs ?
pub fn has_markers(text: &str) -> bool { MARKER.is_match(text) }

/// Éléments à retirer volontairement : numéro de marqueur (`"2"`, `"⟦2⟧"`) ou nom de diagramme.
fn removed(k: &Kept, remove: &[String]) -> bool {
    remove.iter().any(|r| {
        let r = r.trim().trim_start_matches('⟦').trim_end_matches('⟧').trim();
        r == k.n.to_string() || k.diagram.as_deref() == Some(r)
    })
}

fn missing_error(missing: &[&Kept]) -> anyhow::Error {
    let list: Vec<String> = missing.iter().map(|k| k.marker()).collect();
    anyhow::anyhow!(
        "Le nouveau contenu ne contient plus : {}. Ces éléments ne sont pas modifiables en Markdown : gardez chaque marqueur tel quel, à l'endroit voulu (l'élément d'origine y est remis à l'identique). Pour en retirer un volontairement, donnez « retirer » (ex. [\"{}\"]) ; pour un diagramme, confluence_diagramme_supprimer.",
        list.join(", "),
        missing[0].n
    )
}

/// Markdown (avec marqueurs) → format de stockage, chaque marqueur remplacé par l'élément
/// d'origine. Erreur si un marqueur est inconnu, en double, ou absent sans être dans `remove`.
pub fn markdown_to_storage_keeping(markdown: &str, kept: &[Kept], remove: &[String]) -> anyhow::Result<String> {
    let mut used = BTreeSet::new();
    let mut error = None;
    let text = MARKER.replace_all(markdown, |c: &regex::Captures| {
        let n: usize = c[1].parse().unwrap_or(0);
        if !kept.iter().any(|k| k.n == n) {
            error.get_or_insert_with(|| anyhow::anyhow!("Marqueur inconnu : {} (la page en a {}). Relisez la page.", &c[0], kept.len()));
        } else if !used.insert(n) {
            error.get_or_insert_with(|| anyhow::anyhow!("Marqueur en double : {}. Chaque élément ne peut apparaître qu'une fois.", &c[0]));
        }
        format!("OCEKOURKEPT{n}X")
    });
    if let Some(e) = error { return Err(e); }
    let missing: Vec<&Kept> = kept.iter().filter(|k| !used.contains(&k.n) && !removed(k, remove)).collect();
    if !missing.is_empty() { return Err(missing_error(&missing)); }
    let mut storage = markdown_to_storage(&text);
    for k in kept.iter().filter(|k| used.contains(&k.n)) {
        let token = format!("OCEKOURKEPT{}X", k.n);
        storage = storage.replace(&format!("<p>{token}</p>"), &k.xml).replace(&token, &k.xml);
    }
    Ok(storage)
}

/// Format de stockage fourni tel quel : les diagrammes de la page doivent y rester, sauf retrait.
pub fn check_diagrams_kept(current: &str, new: &str, remove: &[String]) -> anyhow::Result<()> {
    let after: Vec<(String, String)> = diagrams(new).into_iter().map(|d| (d.kind, d.name)).collect();
    let missing: Vec<Kept> = protect(current)
        .kept
        .into_iter()
        .filter(|k| k.diagram.is_some())
        .filter(|k| {
            let kind = macro_spans(&k.xml).first().map(|m| m.name.clone()).unwrap_or_default();
            !after.contains(&(kind, k.diagram.clone().unwrap_or_default())) && !removed(k, remove)
        })
        .collect();
    if missing.is_empty() { Ok(()) } else { Err(missing_error(&missing.iter().collect::<Vec<_>>())) }
}

// --- Diagrammes d'une page ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Diagram {
    /// `drawio`, `drawio-sketch` ou `inc-drawio`.
    pub kind: String,
    pub name: String,
    pub revision: Option<i64>,
    /// Page qui porte le fichier (diagramme inclus : la page d'origine).
    pub page_id: Option<String>,
    pub start: usize,
    pub end: usize,
}

pub fn diagrams(storage: &str) -> Vec<Diagram> {
    macro_spans(storage)
        .into_iter()
        .filter(|m| DIAGRAM_MACROS.contains(&m.name.as_str()))
        .filter_map(|m| {
            let xml = &storage[m.start..m.end];
            let name = param(xml, "diagramName").filter(|n| !n.is_empty())?;
            Some(Diagram {
                kind: m.name.clone(),
                name,
                revision: param(xml, "revision").and_then(|r| r.trim().parse().ok()),
                page_id: param(xml, "pageId").filter(|p| !p.is_empty()),
                start: m.start,
                end: m.end,
            })
        })
        .collect()
}

/// Diagramme de la page par son nom ; sans nom, le seul diagramme de la page.
pub fn find_diagram(storage: &str, name: Option<&str>) -> anyhow::Result<Diagram> {
    let all = diagrams(storage);
    let names = || all.iter().map(|d| format!("« {} »", d.name)).collect::<Vec<_>>().join(", ");
    match name {
        Some(n) => all.iter().find(|d| d.name == n).cloned().ok_or_else(|| {
            if all.is_empty() { anyhow::anyhow!("La page ne contient aucun diagramme draw.io.") } else { anyhow::anyhow!("Pas de diagramme « {n} » sur la page. Diagrammes : {}.", names()) }
        }),
        None => match all.len() {
            0 => anyhow::bail!("La page ne contient aucun diagramme draw.io."),
            1 => Ok(all[0].clone()),
            _ => anyhow::bail!("La page contient plusieurs diagrammes ({}) : précisez « nom ».", names()),
        },
    }
}

/// Résumé pour `confluence_page_lire`.
pub fn diagrams_brief(storage: &str) -> Vec<Value> {
    let kept = protect(storage).kept;
    diagrams(storage)
        .into_iter()
        .map(|d| {
            let marker = kept.iter().find(|k| k.diagram.as_deref() == Some(d.name.as_str())).map(|k| k.marker());
            crate::obj! {
                "nom" => d.name, "type" => d.kind, "revision" => d.revision,
                "pageSource" => if d.kind == "inc-drawio" { d.page_id.clone() } else { None }, "marqueur" => marker,
            }
        })
        .collect()
}

/// Macro d'un nouveau diagramme (paramètres posés par l'application draw.io).
pub fn new_macro(name: &str, revision: i64, width: Option<i64>) -> String {
    let p = |k: &str, v: &str| format!(r#"<ac:parameter ac:name="{k}">{}</ac:parameter>"#, escape(v));
    format!(
        r#"<ac:structured-macro ac:name="drawio" ac:schema-version="1" ac:macro-id="{}">{}{}{}<ac:parameter ac:name="width" />{}{}{}{}{}</ac:structured-macro>"#,
        uuid::Uuid::new_v4(),
        p("border", "true"),
        p("diagramName", name),
        p("simpleViewer", "false"),
        p("links", "auto"),
        p("tbstyle", "top"),
        p("lbox", "true"),
        width.map(|w| p("diagramWidth", &w.to_string())).unwrap_or_default(),
        p("revision", &revision.to_string()),
    )
}

/// Insère `xml` dans la page : au début, à la fin, ou après le premier titre `after_heading`.
pub fn insert(storage: &str, xml: &str, position: Option<&str>, after_heading: Option<&str>) -> anyhow::Result<String> {
    if let Some(h) = after_heading {
        static HEADING: Lazy<Regex> = Lazy::new(|| Regex::new(r"<h([1-6])\b[^>]*>([\s\S]*?)</h[1-6]>").unwrap());
        static TAGS: Lazy<Regex> = Lazy::new(|| Regex::new(r"<[^>]+>").unwrap());
        let wanted = h.trim().trim_start_matches('#').trim().to_lowercase();
        let mut titles = vec![];
        for c in HEADING.captures_iter(storage) {
            let text = unescape(&TAGS.replace_all(&c[2], "")).trim().to_string();
            if text.to_lowercase() == wanted {
                let end = c.get(0).unwrap().end();
                return Ok(format!("{}{xml}{}", &storage[..end], &storage[end..]));
            }
            titles.push(format!("« {text} »"));
        }
        anyhow::bail!("Titre « {h} » absent de la page. Titres : {}.", if titles.is_empty() { "aucun".into() } else { titles.join(", ") });
    }
    Ok(match position.unwrap_or("fin") {
        "debut" => format!("{xml}{storage}"),
        _ => format!("{storage}{xml}"),
    })
}

// --- Fichier draw.io (mxfile) ------------------------------------------------------------------

/// Contenu compressé d'un `<diagram>` (base64 de deflate brut d'un texte encodé façon
/// `encodeURIComponent`) → XML.
fn inflate(data: &str) -> anyhow::Result<String> {
    use base64::Engine;
    use std::io::Read;
    let raw = base64::engine::general_purpose::STANDARD
        .decode(data.split_whitespace().collect::<String>())
        .map_err(|_| anyhow::anyhow!("diagramme compressé illisible (base64)"))?;
    let mut out = String::new();
    flate2::read::DeflateDecoder::new(&raw[..]).read_to_string(&mut out).map_err(|_| anyhow::anyhow!("diagramme compressé illisible (deflate)"))?;
    Ok(percent_encoding::percent_decode_str(&out).decode_utf8_lossy().into_owned())
}

/// Compression draw.io (pour les tests et les fichiers d'origine).
pub fn deflate(xml: &str) -> String {
    use base64::Engine;
    use std::io::Write;
    const URI: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
        .remove(b'-').remove(b'_').remove(b'.').remove(b'!').remove(b'~').remove(b'*').remove(b'\'').remove(b'(').remove(b')');
    let encoded = percent_encoding::utf8_percent_encode(xml, URI).to_string();
    let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(encoded.as_bytes()).unwrap();
    base64::engine::general_purpose::STANDARD.encode(e.finish().unwrap())
}

/// Fichier draw.io avec chaque page décompressée (`<mxGraphModel>` lisible).
pub fn decode_mxfile(text: &str) -> anyhow::Result<String> {
    static DIAGRAM: Lazy<Regex> = Lazy::new(|| Regex::new(r"(<diagram\b[^>]*>)([\s\S]*?)(</diagram>)").unwrap());
    let text = text.trim_start_matches('\u{feff}').trim();
    if !text.starts_with("<mxfile") && !text.starts_with("<mxGraphModel") {
        anyhow::bail!("Ce n'est pas un fichier draw.io (<mxfile> attendu).");
    }
    let mut error = None;
    let out = DIAGRAM.replace_all(text, |c: &regex::Captures| {
        let inner = c[2].trim();
        if inner.is_empty() || inner.starts_with('<') {
            return c[0].to_string();
        }
        match inflate(inner) {
            Ok(xml) => format!("{}{xml}{}", &c[1], &c[3]),
            Err(e) => {
                error.get_or_insert(e);
                c[0].to_string()
            }
        }
    });
    match error { Some(e) => Err(e), None => Ok(out.into_owned()) }
}

/// XML fourni par l'agent → fichier draw.io complet, non compressé, vérifié.
pub fn normalize_mxfile(input: &str) -> anyhow::Result<String> {
    let text = input.trim().trim_start_matches('\u{feff}').trim();
    let text = if text.starts_with("<?xml") { text.split_once("?>").map(|(_, r)| r.trim()).unwrap_or(text) } else { text };
    let file = if text.starts_with("<mxfile") {
        decode_mxfile(text)?
    } else if text.starts_with("<diagram") {
        format!(r#"<mxfile host="Ocekour">{text}</mxfile>"#)
    } else if text.starts_with("<mxGraphModel") {
        format!(r#"<mxfile host="Ocekour"><diagram id="{}" name="Page-1">{text}</diagram></mxfile>"#, &uuid::Uuid::new_v4().simple().to_string()[..20])
    } else {
        anyhow::bail!("XML draw.io attendu : <mxfile>, <diagram> ou <mxGraphModel> (voir confluence_diagramme_lire).");
    };
    well_formed(&file)?;
    let file = decode_mxfile(&file)?;
    if !file.contains("<mxGraphModel") || !file.contains("<root") {
        anyhow::bail!("Diagramme incomplet : chaque page doit contenir <mxGraphModel><root>…</root></mxGraphModel>, avec les cellules <mxCell id=\"0\"/> et <mxCell id=\"1\" parent=\"0\"/>.");
    }
    Ok(file)
}

fn well_formed(xml: &str) -> anyhow::Result<()> {
    let mut reader = quick_xml::Reader::from_str(xml);
    reader.config_mut().check_end_names = true;
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Eof) => return Ok(()),
            Ok(_) => {}
            Err(e) => anyhow::bail!("XML draw.io invalide (position {}) : {e}", reader.buffer_position()),
        }
    }
}

/// Largeur du diagramme (première page), d'après la géométrie des formes.
pub fn width(file: &str) -> Option<i64> {
    static GEO: Lazy<Regex> = Lazy::new(|| Regex::new(r#"<mxCell\b(?:[^>"]|"[^"]*")*vertex="1"(?:[^>"]|"[^"]*")*>\s*<mxGeometry\b((?:[^>"]|"[^"]*")*)"#).unwrap());
    let first = file.split("</diagram>").next().unwrap_or(file);
    let num = |a: &str, k: &str| attr(a, k).parse::<f64>().unwrap_or(0.0);
    let (mut min, mut max) = (f64::MAX, f64::MIN);
    for c in GEO.captures_iter(first) {
        let (x, w) = (num(&c[1], "x"), num(&c[1], "width"));
        min = min.min(x);
        max = max.max(x + w);
    }
    (max > min).then(|| (max - min).ceil() as i64 + 2)
}

// --- Pièces jointes ----------------------------------------------------------------------------

/// Pièce jointe d'une page, par nom de fichier.
pub async fn attachment(http: &ServiceHttp, page_id: &str, name: &str) -> anyhow::Result<Option<Value>> {
    let r = http
        .get(&format!("rest/api/content/{page_id}/child/attachment"), vec![("filename", json!(name)), ("expand", json!("version")), ("limit", json!(5))])
        .await?;
    Ok(r["results"].as_array().and_then(|a| a.iter().find(|p| s(&p["title"]) == name)).cloned())
}

/// Fichier draw.io d'un diagramme (version `revision`, sinon la dernière), décompressé.
pub async fn read_file(http: &ServiceHttp, page_id: &str, name: &str, revision: Option<i64>) -> anyhow::Result<(String, i64)> {
    let Some(att) = attachment(http, page_id, name).await? else {
        anyhow::bail!("Fichier du diagramme « {name} » absent des pièces jointes de la page {page_id}.");
    };
    let latest = att["version"]["number"].as_i64().unwrap_or(1);
    let version = revision.filter(|r| *r >= 1 && *r <= latest).unwrap_or(latest);
    let path = format!("download/attachments/{page_id}/{}?version={version}&api=v2", crate::rancher::enc(name));
    let bytes = http.download(&path, 20_000_000).await?;
    let text = String::from_utf8(bytes).map_err(|_| anyhow::anyhow!("Le fichier du diagramme « {name} » n'est pas du texte."))?;
    Ok((decode_mxfile(&text)?, version))
}

/// Enregistre le fichier draw.io (nouvelle pièce jointe ou nouvelle version) ; renvoie sa version.
pub async fn write_file(http: &ServiceHttp, page_id: &str, name: &str, file: &str, comment: &str) -> anyhow::Result<i64> {
    let fields = [("comment", comment), ("minorEdit", "true")];
    let r = match attachment(http, page_id, name).await? {
        Some(att) => http.upload(&format!("rest/api/content/{page_id}/child/attachment/{}/data", s(&att["id"])), name, MEDIA_TYPE, file.as_bytes(), &fields).await?,
        None => http.upload(&format!("rest/api/content/{page_id}/child/attachment"), name, MEDIA_TYPE, file.as_bytes(), &fields).await?,
    };
    let att = if r["results"].is_array() { r["results"][0].clone() } else { r };
    Ok(att["version"]["number"].as_i64().unwrap_or(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRAWIO: &str = r#"<ac:structured-macro ac:name="drawio" ac:schema-version="1" ac:macro-id="a1"><ac:parameter ac:name="diagramName">archi</ac:parameter><ac:parameter ac:name="width" /><ac:parameter ac:name="revision">3</ac:parameter></ac:structured-macro>"#;

    #[test]
    fn macros_imbriquees_autofermantes_et_cdata() {
        let page = format!(
            r#"<p>a</p><ac:structured-macro ac:name="expand"><ac:rich-text-body><p>x</p>{DRAWIO}</ac:rich-text-body></ac:structured-macro><ac:structured-macro ac:name="toc" /><ac:structured-macro ac:name="code"><ac:plain-text-body><![CDATA[</ac:structured-macro>]]></ac:plain-text-body></ac:structured-macro>"#
        );
        let names: Vec<String> = macro_spans(&page).into_iter().map(|m| m.name).collect();
        assert_eq!(names, ["expand", "drawio", "toc", "code"]);
        let p = protect(&page);
        assert_eq!(p.kept.iter().map(|k| k.label.as_str()).collect::<Vec<_>>(), ["diagramme draw.io « archi »", "macro toc"]);
        assert_eq!(p.kept[0].xml, DRAWIO);
        assert!(p.storage.contains("<p>⟦1 · diagramme draw.io « archi »⟧</p>"), "{}", p.storage);
        assert!(p.storage.contains("<p>⟦2 · macro toc⟧</p>"), "{}", p.storage);
        assert!(p.storage.contains("<ac:structured-macro ac:name=\"code\">"), "le code reste converti en bloc");
    }

    #[test]
    fn marqueurs_remis_a_l_identique() {
        let page = format!(r#"<h1>Archi</h1><p>Intro</p>{DRAWIO}<p>Statut : <ac:structured-macro ac:name="status"><ac:parameter ac:name="title">OK</ac:parameter></ac:structured-macro></p>"#);
        let p = protect(&page);
        assert!(p.storage.contains("<p>Statut : ⟦2 · macro status⟧</p>"), "en ligne : {}", p.storage);
        let md = crate::services::markup::storage_to_markdown(&p.storage);
        assert!(md.contains("⟦1 · diagramme draw.io « archi »⟧"), "{md}");
        // Texte modifié, marqueurs gardés : diagramme intact.
        let edited = md.replace("Intro", "Introduction **revue**");
        let out = markdown_to_storage_keeping(&edited, &p.kept, &[]).unwrap();
        assert!(out.contains(&format!("<p>Introduction <strong>revue</strong></p>\n{DRAWIO}")), "{out}");
        assert!(out.contains(r#"<p>Statut : <ac:structured-macro ac:name="status">"#), "{out}");
        // Marqueur oublié : refusé ; retrait explicite par numéro ou par nom : accepté.
        let dropped = edited.replace("⟦1 · diagramme draw.io « archi »⟧", "");
        let e = markdown_to_storage_keeping(&dropped, &p.kept, &[]).unwrap_err().to_string();
        assert!(e.contains("ne contient plus : ⟦1 · diagramme draw.io « archi »⟧"), "{e}");
        assert!(!markdown_to_storage_keeping(&dropped, &p.kept, &["1".into()]).unwrap().contains("drawio"));
        assert!(markdown_to_storage_keeping(&dropped, &p.kept, &["archi".into()]).is_ok());
        // Numéro seul suffit ; inconnu ou en double : refusé.
        let short = edited.replace("⟦1 · diagramme draw.io « archi »⟧", "⟦1⟧");
        assert!(markdown_to_storage_keeping(&short, &p.kept, &[]).unwrap().contains(DRAWIO));
        assert!(markdown_to_storage_keeping(&format!("{edited}\n\n⟦9⟧"), &p.kept, &[]).unwrap_err().to_string().contains("inconnu"));
        assert!(markdown_to_storage_keeping(&format!("{edited}\n\n⟦1⟧"), &p.kept, &[]).unwrap_err().to_string().contains("double"));
    }

    #[test]
    fn stockage_sans_le_diagramme_refuse() {
        let page = format!("<p>a</p>{DRAWIO}");
        assert!(check_diagrams_kept(&page, &format!("<p>b</p>{DRAWIO}"), &[]).is_ok());
        assert!(check_diagrams_kept(&page, "<p>b</p>", &[]).unwrap_err().to_string().contains("archi"));
        assert!(check_diagrams_kept(&page, "<p>b</p>", &["archi".into()]).is_ok());
    }

    #[test]
    fn parametres_et_insertion() {
        assert_eq!(param(DRAWIO, "revision").as_deref(), Some("3"));
        assert_eq!(param(DRAWIO, "width").as_deref(), Some(""));
        let x = set_param(DRAWIO, "revision", "4");
        assert_eq!(param(&x, "revision").as_deref(), Some("4"));
        let y = set_param(&x, "diagramWidth", "300");
        assert!(y.starts_with(r#"<ac:structured-macro ac:name="drawio" ac:schema-version="1" ac:macro-id="a1"><ac:parameter ac:name="diagramWidth">300</ac:parameter>"#), "{y}");
        let page = "<h1>A</h1><p>x</p><h2>Schéma &amp; flux</h2><p>y</p>";
        assert_eq!(insert(page, "M", None, Some("## Schéma & flux")).unwrap(), "<h1>A</h1><p>x</p><h2>Schéma &amp; flux</h2>M<p>y</p>");
        assert!(insert(page, "M", None, Some("Z")).unwrap_err().to_string().contains("« A », « Schéma & flux »"));
        assert!(insert(page, "M", Some("debut"), None).unwrap().starts_with('M'));
        let m = new_macro("flux \"v2\"", 1, Some(120));
        assert_eq!(diagrams(&m)[0].name, "flux \"v2\"");
        assert_eq!(diagrams(&m)[0].revision, Some(1));
    }

    #[test]
    fn fichier_drawio() {
        let model = r#"<mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/><mxCell id="a" value="API &lt;b&gt;REST&lt;/b&gt;" vertex="1" parent="1"><mxGeometry x="10" y="10" width="100" height="40" as="geometry"/></mxCell><UserObject label="Base" id="b"><mxCell vertex="1" parent="1"><mxGeometry x="200" y="10" width="80" height="40" as="geometry"/></mxCell></UserObject><mxCell id="e" value="SQL" edge="1" source="a" target="b" parent="1"><mxGeometry relative="1" as="geometry"/></mxCell></root></mxGraphModel>"#;
        let compressed = format!(r#"<mxfile host="drawio"><diagram id="d" name="Vue">{}</diagram></mxfile>"#, deflate(model));
        let file = decode_mxfile(&compressed).unwrap();
        assert_eq!(file, format!(r#"<mxfile host="drawio"><diagram id="d" name="Vue">{model}</diagram></mxfile>"#));
        assert_eq!(width(&file), Some(272));
        let wrapped = normalize_mxfile(model).unwrap();
        assert!(wrapped.starts_with(r#"<mxfile host="Ocekour"><diagram id=""#) && wrapped.contains("name=\"Page-1\""), "{wrapped}");
        assert_eq!(normalize_mxfile(&compressed).unwrap(), file);
        assert!(normalize_mxfile("<mxGraphModel><root></mxGraphModel>").unwrap_err().to_string().contains("invalide"));
        assert!(normalize_mxfile("<mxGraphModel/>").unwrap_err().to_string().contains("incomplet"));
        assert!(normalize_mxfile("bonjour").is_err());
    }
}
