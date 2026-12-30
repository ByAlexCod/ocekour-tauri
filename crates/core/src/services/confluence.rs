//! Outils Confluence Data Center (API REST « content »). Pages désignées par id ou URL web.

use super::drawio::{self, Diagram};
use super::drawio_schema;
use super::http::ServiceHttp;
use super::markup::{SignatureFormat, markdown_to_storage, sign, storage_to_markdown};
use super::s;
use super::tools::{WriteResult, read, write};
use crate::mcp::{Args, Tool};
use crate::obj;
use crate::schema::{self as z, S};
use serde_json::{Value, json};

const LABEL: &str = "ocekour";
const VERSION_MESSAGE: &str = "via Ocekour (agent IA)";

/// Page : id, ou espace + titre.
#[derive(Debug, Clone, PartialEq)]
pub enum PageRef {
    Id(String),
    Title { space: String, title: String },
}

/// Id de page, ou espace + titre, à partir d'un id ou d'une URL web Confluence.
pub fn page_ref(input: &str) -> anyhow::Result<PageRef> {
    let value = input.trim();
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) { return Ok(PageRef::Id(value.into())); }
    static PAGE_ID: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"[?&]pageId=(\d+)").unwrap());
    static PAGES: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"/pages/(\d+)(?:/|$|\?|#)").unwrap());
    static DISPLAY: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"/display/([^/?#]+)/([^?#]+)").unwrap());
    if let Some(c) = PAGE_ID.captures(value).or_else(|| PAGES.captures(value)) { return Ok(PageRef::Id(c[1].into())); }
    if let Some(c) = DISPLAY.captures(value) {
        let decode = |s: &str| percent_encoding::percent_decode_str(s).decode_utf8_lossy().to_string();
        return Ok(PageRef::Title { space: decode(&c[1]), title: decode(&c[2].replace('+', " ")) });
    }
    anyhow::bail!("Page Confluence illisible : {input} (id ou URL de la page).")
}

fn page_s() -> S { z::string().min(1).describe("Id de la page, ou son URL web") }
fn format_s() -> S { z::enumeration(&["markdown", "stockage"]).optional().describe("markdown (défaut) ou stockage (XHTML Confluence tel quel)") }

fn storage(value: &str, format: Option<String>) -> String {
    if format.as_deref() == Some("stockage") { value.into() } else { markdown_to_storage(value) }
}

fn web_of(http: &ServiceHttp, c: &Value) -> String {
    match c["_links"]["webui"].as_str() {
        Some(w) => http.web(w),
        None => http.web(&format!("pages/viewpage.action?pageId={}", s(&c["id"]))),
    }
}

fn brief(http: &ServiceHttp, c: &Value) -> Value {
    obj! {
        "id" => c["id"], "titre" => c["title"], "type" => c["type"], "espace" => c["space"]["key"],
        "version" => c["version"]["number"], "maj" => c["version"]["when"], "url" => web_of(http, c),
    }
}

fn arr(v: &Value) -> &[Value] { v.as_array().map(|a| a.as_slice()).unwrap_or_default() }
fn opt(a: &Value, k: &str) -> Value { a.get(k).cloned().unwrap_or(Value::Null) }

/// Page (id) à partir d'un id, d'une URL ou d'espace + titre.
async fn resolve(http: &ServiceHttp, input: &str) -> anyhow::Result<String> {
    match page_ref(input)? {
        PageRef::Id(id) => Ok(id),
        PageRef::Title { space, title } => {
            let found = http.get("rest/api/content", vec![("spaceKey", json!(space)), ("title", json!(title))]).await?;
            arr(&found["results"]).first().map(|p| s(&p["id"])).ok_or_else(|| anyhow::anyhow!("Page « {title} » introuvable dans l'espace {space}."))
        }
    }
}

async fn add_label(http: &ServiceHttp, id: &str) {
    let _ = http.post(&format!("rest/api/content/{id}/label"), json!([{ "prefix": "global", "name": LABEL }])).await;
}

/// Page avec son contenu (format de stockage).
async fn page_with_body(http: &ServiceHttp, id: &str) -> anyhow::Result<Value> {
    Ok(http.get(&format!("rest/api/content/{id}"), vec![("expand", json!("body.storage,version,space"))]).await?)
}

/// Enregistre une nouvelle version de la page (message « via Ocekour », libellé « ocekour »).
async fn put_page(http: &ServiceHttp, current: &Value, storage: &str, title: Option<String>) -> anyhow::Result<Value> {
    let id = s(&current["id"]);
    let c = http.put(&format!("rest/api/content/{id}"), Some(json!({
        "id": id,
        "type": if current["type"].is_null() { json!("page") } else { current["type"].clone() },
        "title": title.map(Value::String).unwrap_or_else(|| current["title"].clone()),
        "space": { "key": current["space"]["key"] },
        "version": { "number": current["version"]["number"].as_i64().unwrap_or(0) + 1, "message": VERSION_MESSAGE },
        "body": { "storage": { "value": storage, "representation": "storage" } },
    })), vec![]).await?;
    add_label(http, &id).await;
    Ok(c)
}

fn page_result(http: &ServiceHttp, c: &Value, extra: Value) -> WriteResult {
    let url = web_of(http, c);
    let mut value = brief(http, c);
    value["url"] = json!(url);
    if let (Some(v), Some(e)) = (value.as_object_mut(), extra.as_object()) { v.extend(e.clone()); }
    WriteResult { value, url: Some(url) }
}

fn retirer_s() -> S {
    z::array(z::string()).optional().describe("Éléments à retirer volontairement : numéros de marqueur (\"2\") ou noms de diagramme. Sans cela, un marqueur absent du contenu est refusé")
}

fn schema_s() -> S {
    let any = || z::any().optional();
    let text = || z::string().optional();
    let num = || z::number().optional();
    let flag = || z::boolean().optional();
    let shape = z::object(vec![
        ("id", any().describe("Identifiant unique")),
        ("texte", text().describe("Libellé (\\n : retour à la ligne)")),
        ("html", flag()),
        ("forme", text().describe(&format!("{} ; ou mxgraph.… (bibliothèques draw.io)", drawio_schema::SHAPES.iter().map(|s| s.0).collect::<Vec<_>>().join(", ")))),
        ("image", text().describe("URL d'une image : la forme devient cette image")),
        ("dans", any().describe("Id du conteneur")),
        ("x", num()), ("y", num()), ("largeur", num()), ("hauteur", num()),
        ("aDroiteDe", any()), ("aGaucheDe", any()), ("sous", any()), ("auDessusDe", any()),
        ("ecart", num()), ("aligner", text().describe("debut, centre, fin")),
        ("couleur", text().describe(&format!("{}, ou #rrggbb", drawio_schema::COLORS.iter().map(|c| c.0).collect::<Vec<_>>().join(", ")))),
        ("remplissage", text()), ("degrade", text()), ("contour", text()), ("epaisseur", num()),
        ("pointilles", flag()), ("arrondi", flag()), ("ombre", flag()), ("opacite", num()), ("rotation", num()),
        ("texteCouleur", text()), ("police", text()), ("taillePolice", num()), ("gras", flag()), ("italique", flag()), ("souligne", flag()),
        ("alignement", text().describe("gauche, centre, droite")), ("alignementVertical", text().describe("haut, milieu, bas")),
        ("positionTexte", text().describe("dedans, dessous, dessus, gauche, droite")),
        ("lien", text()), ("infobulle", text()),
        ("style", text().describe("Style draw.io brut (renvoyé par confluence_diagramme_lire)")),
    ]).loose();
    let link = z::object(vec![
        ("id", any()), ("de", any().describe("Id de la forme de départ")), ("vers", any().describe("Id de la forme d'arrivée")),
        ("texte", text()), ("html", flag()),
        ("trace", text().describe(&drawio_schema::ROUTES.iter().map(|r| r.0).collect::<Vec<_>>().join(", "))),
        ("trait", text().describe("plein, pointilles")),
        ("debut", text().describe(&drawio_schema::ARROWS.iter().map(|a| a.0).collect::<Vec<_>>().join(", "))),
        ("fin", text()), ("fleche", text().describe("simple, double, aucune")),
        ("couleur", text()), ("epaisseur", num()), ("texteCouleur", text()), ("taillePolice", num()), ("gras", flag()), ("italique", flag()), ("souligne", flag()), ("opacite", num()),
        ("sortie", any().describe("haut, bas, gauche, droite, ou [x, y]")), ("entree", any()),
        ("points", any().describe("Points de passage [[x, y], …]")),
        ("style", text()),
    ]).loose();
    z::object(vec![
        ("titre", text()),
        ("sens", text().describe("vertical (défaut) ou horizontal")),
        ("espacement", any().describe("{ couches, formes } en pixels")),
        ("page", any().describe("{ largeur, hauteur, fond, grille }")),
        ("formes", z::array(shape)),
        ("liens", z::array(link).optional()),
        ("avertissements", any()),
    ])
    .loose()
    .optional()
    .describe(drawio_schema::GUIDE)
}

/// Fichier draw.io à partir de « schema » ou « xml » (exactement un des deux).
fn diagram_file(a: &Value, existing: Option<&str>) -> anyhow::Result<String> {
    match (a.get("schema").filter(|v| !v.is_null()), a.get("xml").and_then(|v| v.as_str())) {
        (Some(_), Some(_)) => anyhow::bail!("Donnez « schema » ou « xml », pas les deux."),
        (Some(schema), None) => match existing {
            Some(file) => drawio_schema::replace_first_page(file, schema),
            None => drawio_schema::to_mxfile(schema),
        },
        (None, Some(xml)) => drawio::normalize_mxfile(xml),
        (None, None) => anyhow::bail!("Donnez le diagramme : « schema » (formes et liens, voir confluence_diagramme_aide) ou « xml » (draw.io)."),
    }
}

/// Remplace les macros d'un diagramme (de la fin vers le début).
fn rewrite_macros(storage: &str, list: &[Diagram], mut f: impl FnMut(&str) -> String) -> String {
    let mut out = storage.to_string();
    for d in list.iter().rev() {
        let new = f(&storage[d.start..d.end]);
        out.replace_range(d.start..d.end, &new);
    }
    out
}

const PREVIEW: &str = "La page affiche le diagramme à jour. L'image d'aperçu (PNG : export PDF, vignettes) n'est pas produite par Ocekour : elle l'est à la prochaine ouverture du diagramme dans l'éditeur draw.io.";

fn diagram_name(a: &Value) -> anyhow::Result<String> {
    let name = a.string("nom").trim().to_string();
    if name.is_empty() || name.contains(['/', '\\']) || name.to_lowercase().ends_with(".png") {
        anyhow::bail!("Nom de diagramme invalide : « {name} » (sans / ni \\, sans .png).");
    }
    Ok(name)
}

pub fn tools() -> Vec<Tool> {
    const C: &str = "confluence";
    let mut t = vec![];

    t.push(read(C, "confluence_chercher", "Chercher (CQL)",
        "Recherche CQL (ex. « space = DEV AND title ~ \"déploiement\" ») ou texte simple (cherché dans le contenu des pages).",
        vec![
            ("requete", z::string().min(1).describe("CQL, ou texte simple")),
            ("espace", z::string().optional().describe("Clé d'espace (texte simple seulement)")),
            ("debut", z::int().min(0).optional()),
            ("max", z::int().min(1).max(100).optional().describe("25 par défaut")),
        ],
        |a, http| async move {
            static CQL: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"(?i)(=|~|\bin\b|\border by\b)").unwrap());
            let requete = a.string("requete");
            let cql = if CQL.is_match(&requete) {
                requete
            } else {
                let text: String = requete.chars().map(|c| if c == '"' || c == '\\' { ' ' } else { c }).collect();
                format!("text ~ \"{text}\" AND type = page{}", a.str("espace").map(|e| format!(" AND space = \"{e}\"")).unwrap_or_default())
            };
            let r = http.get("rest/api/content/search", vec![("cql", json!(cql)), ("start", opt(&a, "debut")), ("limit", json!(a.int("max").unwrap_or(25))), ("expand", json!("space,version"))]).await?;
            Ok(obj! {
                "cql" => cql, "total" => if r["totalSize"].is_null() { r["size"].clone() } else { r["totalSize"].clone() },
                "resultats" => arr(&r["results"]).iter().map(|c| brief(&http, c)).collect::<Vec<_>>(),
            })
        }));

    t.push(read(C, "confluence_page_lire", "Lire une page",
        "Page en Markdown (ou format de stockage), avec version (nécessaire pour la modifier), espace, parents, libellés et diagrammes draw.io. En Markdown, les éléments non représentables (diagrammes draw.io, macros sans texte, images) sont des marqueurs ⟦n · description⟧ : gardez-les tels quels en modifiant la page, ils y sont remis à l'identique.",
        vec![("page", page_s()), ("format", format_s())],
        |a, http| async move {
            let id = resolve(&http, &a.string("page")).await?;
            let c = http.get(&format!("rest/api/content/{id}"), vec![("expand", json!("body.storage,version,space,ancestors,metadata.labels"))]).await?;
            let body = s(&c["body"]["storage"]["value"]);
            let mut out = brief(&http, &c);
            let diagrams = drawio::diagrams_brief(&body);
            let extra = obj! {
                "auteur" => c["version"]["by"]["displayName"],
                "parents" => arr(&c["ancestors"]).iter().map(|p| json!({ "id": p["id"], "titre": p["title"] })).collect::<Vec<_>>(),
                "libelles" => arr(&c["metadata"]["labels"]["results"]).iter().map(|l| l["name"].clone()).collect::<Vec<_>>(),
                "diagrammes" => if diagrams.is_empty() { None } else { Some(diagrams) },
                "contenu" => if a.str("format").as_deref() == Some("stockage") { body } else { storage_to_markdown(&drawio::protect(&body).storage) },
            };
            out.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
            Ok(out)
        }));

    t.push(read(C, "confluence_espace", "Arborescence d’un espace", "Pages racines d'un espace, ou enfants d'une page (parent).",
        vec![
            ("espace", z::string().optional().describe("Clé de l'espace (pages racines)")),
            ("parent", page_s().optional().describe("Page dont on veut les enfants")),
            ("debut", z::int().min(0).optional()),
            ("max", z::int().min(1).max(200).optional()),
        ],
        |a, http| async move {
            let base = vec![("start", opt(&a, "debut")), ("limit", json!(a.int("max").unwrap_or(100))), ("expand", json!("children.page,version"))];
            let results = if let Some(parent) = a.str("parent") {
                let id = resolve(&http, &parent).await?;
                http.get(&format!("rest/api/content/{id}/child/page"), base).await?["results"].clone()
            } else if let Some(space) = a.str("espace") {
                let mut q = base;
                q.push(("depth", json!("root")));
                http.get(&format!("rest/api/space/{}/content/page", crate::rancher::enc(&space)), q).await?["results"].clone()
            } else {
                let spaces = http.get("rest/api/space", vec![("limit", json!(a.int("max").unwrap_or(100))), ("start", opt(&a, "debut"))]).await?;
                return Ok(Value::Array(arr(&spaces["results"]).iter().map(|sp| obj! { "cle" => sp["key"], "nom" => sp["name"], "type" => sp["type"] }).collect()));
            };
            Ok(Value::Array(arr(&results).iter().map(|c| {
                let mut v = brief(&http, c);
                if !c["children"]["page"]["size"].is_null() { v.as_object_mut().unwrap().insert("enfants".into(), c["children"]["page"]["size"].clone()); }
                v
            }).collect()))
        }));

    t.push(read(C, "confluence_pieces_jointes", "Pièces jointes",
        "Pièces jointes d’une page ; avec « fichier », renvoie son contenu s’il est textuel (1 Mo au plus).",
        vec![("page", page_s()), ("fichier", z::string().optional().describe("Nom du fichier à lire"))],
        |a, http| async move {
            let id = resolve(&http, &a.string("page")).await?;
            let r = http.get(&format!("rest/api/content/{id}/child/attachment"), vec![("limit", json!(200))]).await?;
            let list: Vec<Value> = arr(&r["results"]).iter().map(|p| obj! {
                "nom" => p["title"],
                "type" => if p["extensions"]["mediaType"].is_null() { p["metadata"]["mediaType"].clone() } else { p["extensions"]["mediaType"].clone() },
                "taille" => p["extensions"]["fileSize"],
                "url" => http.web(p["_links"]["download"].as_str().unwrap_or_default()),
            }).collect();
            let Some(name) = a.str("fichier") else { return Ok(Value::Array(list)) };
            let Some(file) = list.iter().find(|p| p["nom"] == json!(name)) else {
                anyhow::bail!("{name} absent. Pièces jointes : {}.", list.iter().map(|p| s(&p["nom"])).collect::<Vec<_>>().join(", "));
            };
            if file["taille"].as_f64().unwrap_or(0.0) > 1_000_000.0 { anyhow::bail!("{name} dépasse 1 Mo."); }
            static TEXT: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"^text/|json|xml|yaml|csv|javascript|sql").unwrap());
            if let Some(kind) = file["type"].as_str() {
                if !TEXT.is_match(kind) { anyhow::bail!("{name} n'est pas un fichier texte ({kind})."); }
            }
            Ok(Value::String(http.get_text(&s(&file["url"]), vec![]).await?))
        }));

    t.push(write(C, "confluence_page_creer", "Créer une page", "Crée une page dans un espace, sous un parent éventuel. Libellé « ocekour » ajouté.",
        vec![
            ("espace", z::string().min(1).describe("Clé de l'espace")),
            ("titre", z::string().min(1)),
            ("contenu", z::string()),
            ("format", format_s()),
            ("parent", page_s().optional()),
        ],
        |a| Ok(format!("{} : {}", a.string("espace"), a.string("titre").chars().take(80).collect::<String>())),
        false,
        |a, http| async move {
            if a.str("format").as_deref() != Some("stockage") && drawio::has_markers(&a.string("contenu")) {
                anyhow::bail!("Les marqueurs ⟦n · …⟧ désignent des éléments d'une page existante : ils ne servent qu'à confluence_page_modifier. Pour une nouvelle page, ajoutez les diagrammes avec confluence_diagramme_creer.");
            }
            let parent = match a.str("parent") { Some(p) => Some(resolve(&http, &p).await?), None => None };
            let mut body = json!({
                "type": "page", "title": a["titre"], "space": { "key": a["espace"] },
                "body": { "storage": { "value": storage(&a.string("contenu"), a.str("format")), "representation": "storage" } },
            });
            if let Some(p) = parent { body["ancestors"] = json!([{ "id": p }]); }
            let c = http.post("rest/api/content", body).await?;
            add_label(&http, &s(&c["id"])).await;
            let url = web_of(&http, &c);
            let mut value = brief(&http, &c);
            value["url"] = json!(url);
            Ok(WriteResult { value, url: Some(url) })
        }));

    t.push(write(C, "confluence_page_modifier", "Modifier une page",
        "Remplace le contenu (et éventuellement le titre) d’une page. « version » : celle lue avec confluence_page_lire ; refusé si la page a changé depuis. Les marqueurs ⟦n · …⟧ du Markdown lu (diagrammes draw.io, macros, images) doivent rester dans le contenu, à l'endroit voulu : chacun est remis à l'identique. Un marqueur absent est refusé, sauf s'il est dans « retirer ». En format stockage, les diagrammes de la page doivent aussi y rester. Message de version « via Ocekour » et libellé « ocekour ».",
        vec![
            ("page", page_s()),
            ("version", z::int().min(1).describe("Version lue (contrôle de modification concurrente)")),
            ("contenu", z::string()),
            ("format", format_s()),
            ("titre", z::string().optional()),
            ("retirer", retirer_s()),
        ],
        |a| Ok(format!("page {}", a.string("page"))),
        false,
        |a, http| async move {
            let id = resolve(&http, &a.string("page")).await?;
            let current = page_with_body(&http, &id).await?;
            let number = current["version"]["number"].as_i64();
            let read_version = a.int("version").unwrap_or(0);
            if number != Some(read_version) {
                anyhow::bail!(
                    "La page a changé depuis sa lecture (version {}, lue : {read_version}) : relisez-la avant de la modifier.",
                    number.map(|n| n.to_string()).unwrap_or_else(|| "?".into())
                );
            }
            let before = s(&current["body"]["storage"]["value"]);
            let remove: Vec<String> = a["retirer"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
            let contenu = a.string("contenu");
            let new = if a.str("format").as_deref() == Some("stockage") {
                drawio::check_diagrams_kept(&before, &contenu, &remove)?;
                contenu
            } else {
                drawio::markdown_to_storage_keeping(&contenu, &drawio::protect(&before).kept, &remove)?
            };
            let c = put_page(&http, &current, &new, a.str("titre")).await?;
            Ok(page_result(&http, &c, json!({})))
        }));

    t.push(read(C, "confluence_diagramme_aide", "Aide : dessiner un diagramme draw.io",
        "Guide complet pour dessiner un diagramme draw.io sans connaître draw.io : formes disponibles (organigramme, architecture, UML, bibliothèques draw.io), couleurs, mise en forme, placement automatique / exact / relatif, liens (tracés, flèches, points de passage, ancrages), exemples. À lire avant confluence_diagramme_creer.",
        vec![],
        |_a, _http| async move { Ok(drawio_schema::guide()) }));

    t.push(read(C, "confluence_diagramme_lire", "Lire un diagramme draw.io",
        "Diagramme draw.io d'une page, sous forme de schéma (formes avec texte, position, taille et style ; liens) à modifier puis renvoyer à confluence_diagramme_modifier. Avec xml: true, le fichier draw.io complet en plus.",
        vec![
            ("page", page_s()),
            ("nom", z::string().optional().describe("Nom du diagramme (voir « diagrammes » de confluence_page_lire) ; facultatif s'il n'y en a qu'un")),
            ("xml", z::boolean().optional().describe("Inclure le fichier draw.io (XML)")),
        ],
        |a, http| async move {
            let id = resolve(&http, &a.string("page")).await?;
            let c = page_with_body(&http, &id).await?;
            let d = drawio::find_diagram(&s(&c["body"]["storage"]["value"]), a.str("nom").as_deref())?;
            let source = if d.kind == "inc-drawio" { d.page_id.clone().unwrap_or_else(|| id.clone()) } else { id.clone() };
            let (file, version) = drawio::read_file(&http, &source, &d.name, d.revision).await?;
            Ok(obj! {
                "nom" => d.name, "type" => d.kind, "page" => id,
                "pageSource" => if source != id { Some(source) } else { None },
                "revision" => version,
                "schema" => drawio_schema::from_mxfile(&file),
                "xml" => if a.bool("xml") == Some(true) { Some(file) } else { None },
            })
        }));

    t.push(write(C, "confluence_diagramme_creer", "Créer un diagramme draw.io",
        "Ajoute un diagramme draw.io à une page : au début, à la fin (défaut) ou après un titre. Décrivez-le avec « schema » (formes et liens : voir confluence_diagramme_aide), ou « xml » (draw.io). Le reste de la page est inchangé. Renvoie la nouvelle version de la page.",
        vec![
            ("page", page_s()),
            ("nom", z::string().min(1).describe("Nom du diagramme (unique sur la page)")),
            ("schema", schema_s()),
            ("xml", z::string().optional().describe("Fichier draw.io (<mxfile> ou <mxGraphModel>), à la place de « schema »")),
            ("position", z::enumeration(&["debut", "fin"]).optional()),
            ("apresTitre", z::string().optional().describe("Texte d'un titre de la page : le diagramme est placé juste après")),
        ],
        |a| Ok(format!("page {} : diagramme {}", a.string("page"), a.string("nom"))),
        false,
        |a, http| async move {
            let id = resolve(&http, &a.string("page")).await?;
            let name = diagram_name(&a)?;
            let c = page_with_body(&http, &id).await?;
            let before = s(&c["body"]["storage"]["value"]);
            if drawio::diagrams(&before).iter().any(|d| d.name == name) { anyhow::bail!("La page a déjà un diagramme « {name} » : confluence_diagramme_modifier pour le changer."); }
            if drawio::attachment(&http, &id, &name).await?.is_some() { anyhow::bail!("Une pièce jointe de la page s'appelle déjà « {name} » : choisissez un autre nom."); }
            let file = diagram_file(&a, None)?;
            drawio::insert(&before, "", a.str("position").as_deref(), a.str("apresTitre").as_deref())?;
            let revision = drawio::write_file(&http, &id, &name, &file, VERSION_MESSAGE).await?;
            let new = drawio::insert(&before, &drawio::new_macro(&name, revision, drawio::width(&file)), a.str("position").as_deref(), a.str("apresTitre").as_deref())?;
            let c = put_page(&http, &c, &new, None).await?;
            Ok(page_result(&http, &c, json!({ "diagramme": name, "revision": revision, "apercu": PREVIEW })))
        }));

    t.push(write(C, "confluence_diagramme_modifier", "Modifier un diagramme draw.io",
        "Remplace le contenu d'un diagramme draw.io (nouvelle version de son fichier ; l'historique draw.io est gardé). Avec « schema » : relisez-le avec confluence_diagramme_lire, modifiez-le, renvoyez-le (positions et styles gardés = apparence gardée ; les autres pages du diagramme sont conservées). Avec « xml » : fichier draw.io complet. Le texte de la page est inchangé.",
        vec![
            ("page", page_s()),
            ("nom", z::string().optional().describe("Nom du diagramme ; facultatif s'il n'y en a qu'un")),
            ("schema", schema_s()),
            ("xml", z::string().optional().describe("Fichier draw.io (<mxfile> ou <mxGraphModel>), à la place de « schema »")),
        ],
        |a| Ok(format!("page {} : diagramme {}", a.string("page"), a.str("nom").unwrap_or_default())),
        false,
        |a, http| async move {
            let id = resolve(&http, &a.string("page")).await?;
            let c = page_with_body(&http, &id).await?;
            let before = s(&c["body"]["storage"]["value"]);
            let d = drawio::find_diagram(&before, a.str("nom").as_deref())?;
            if d.kind == "inc-drawio" {
                anyhow::bail!("« {} » est inclus depuis la page {} : modifiez-le sur cette page (confluence_diagramme_modifier, page {}).", d.name, d.page_id.clone().unwrap_or_else(|| "?".into()), d.page_id.clone().unwrap_or_default());
            }
            let existing = drawio::read_file(&http, &id, &d.name, None).await.ok().map(|(f, _)| f);
            let file = diagram_file(&a, existing.as_deref())?;
            let revision = drawio::write_file(&http, &id, &d.name, &file, VERSION_MESSAGE).await?;
            let same: Vec<Diagram> = drawio::diagrams(&before).into_iter().filter(|x| x.name == d.name && x.kind != "inc-drawio").collect();
            let width = drawio::width(&file);
            let new = rewrite_macros(&before, &same, |xml| {
                let mut m = drawio::set_param(xml, "revision", &revision.to_string());
                if let (Some(w), Some(_)) = (width, drawio::param(&m, "diagramWidth")) { m = drawio::set_param(&m, "diagramWidth", &w.to_string()); }
                m
            });
            let c = put_page(&http, &c, &new, None).await?;
            Ok(page_result(&http, &c, json!({ "diagramme": d.name, "revision": revision, "apercu": PREVIEW })))
        }));

    t.push(write(C, "confluence_diagramme_supprimer", "Supprimer un diagramme draw.io",
        "Retire un diagramme draw.io de la page (le reste de la page est inchangé). Ses fichiers restent en pièces jointes (historique de la page) sauf avec supprimerFichiers: true. Un diagramme inclus ailleurs (inc-drawio) qui pointe vers ces fichiers ne s'affichera plus s'ils sont supprimés.",
        vec![
            ("page", page_s()),
            ("nom", z::string().min(1).describe("Nom du diagramme")),
            ("supprimerFichiers", z::boolean().optional().describe("Supprimer aussi le fichier draw.io et son aperçu PNG (définitif)")),
        ],
        |a| Ok(format!("page {} : diagramme {}", a.string("page"), a.string("nom"))),
        true,
        |a, http| async move {
            let id = resolve(&http, &a.string("page")).await?;
            let c = page_with_body(&http, &id).await?;
            let before = s(&c["body"]["storage"]["value"]);
            let d = drawio::find_diagram(&before, Some(&a.string("nom")))?;
            let same: Vec<Diagram> = drawio::diagrams(&before).into_iter().filter(|x| x.name == d.name).collect();
            let new = rewrite_macros(&before, &same, |_| String::new());
            let c = put_page(&http, &c, &new, None).await?;
            let mut deleted = vec![];
            if a.bool("supprimerFichiers") == Some(true) && d.kind != "inc-drawio" {
                for file in [d.name.clone(), format!("{}.png", d.name)] {
                    if let Some(att) = drawio::attachment(&http, &id, &file).await? {
                        http.delete(&format!("rest/api/content/{}", s(&att["id"]))).await?;
                        deleted.push(file);
                    }
                }
            }
            Ok(page_result(&http, &c, json!({ "diagramme": d.name, "retires": same.len(), "fichiersSupprimes": deleted })))
        }));

    t.push(write(C, "confluence_commenter", "Commenter une page", "Ajoute un commentaire à une page.",
        vec![("page", page_s()), ("texte", z::string().min(1)), ("format", format_s())],
        |a| Ok(format!("page {}", a.string("page"))),
        false,
        |a, http| async move {
            let id = resolve(&http, &a.string("page")).await?;
            let c = http.post("rest/api/content", json!({
                "type": "comment", "container": { "id": id, "type": "page" },
                "body": { "storage": { "value": sign(&storage(&a.string("texte"), a.str("format")), SignatureFormat::Storage), "representation": "storage" } },
            })).await?;
            let page = http.get(&format!("rest/api/content/{id}"), vec![]).await?;
            let web = web_of(&http, &page);
            let cid = s(&c["id"]);
            let url = format!("{web}{}focusedCommentId={cid}#comment-{cid}", if web.contains('?') { '&' } else { '?' });
            Ok(WriteResult { value: json!({ "commentaire": c["id"], "url": url }), url: Some(url) })
        }));

    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references_de_page() {
        assert_eq!(page_ref("123").unwrap(), PageRef::Id("123".into()));
        assert_eq!(page_ref("https://wiki.intra/pages/viewpage.action?pageId=456").unwrap(), PageRef::Id("456".into()));
        assert_eq!(page_ref("https://wiki.intra/spaces/DEV/pages/789/Titre").unwrap(), PageRef::Id("789".into()));
        assert_eq!(page_ref("https://wiki.intra/display/DEV/Mon+titre").unwrap(), PageRef::Title { space: "DEV".into(), title: "Mon titre".into() });
        assert!(page_ref("nimporte").is_err());
    }
}
