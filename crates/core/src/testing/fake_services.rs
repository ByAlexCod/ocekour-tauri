//! Faux GitLab, Jira, Confluence et Rocket.Chat (réponses réduites mais au format réel), sous
//! des chemins différents d'un même serveur : /gitlab, /jira, /confluence, /chat.

use super::http::{Req, Resp, TestServer, handler, start};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

pub const GITLAB_TOKEN: &str = "glpat-test-123";
pub const JIRA_TOKEN: &str = "jira-pat-456";
pub const CONFLUENCE_TOKEN: &str = "conf-pat-789";
pub const ROCKETCHAT_TOKEN: &str = "rc-token";
pub const ROCKETCHAT_USER: &str = "rc-user";

/// Diff d'un fichier de la MR !12 : ligne 2 remplacée, une ligne ajoutée.
pub const FAKE_DIFF: &str = "@@ -1,4 +1,5 @@\n un\n-deux\n+deux bis\n+nouvelle\n trois\n quatre\n";

#[derive(Debug, Clone)]
pub struct Recorded {
    pub method: String,
    /// `/service/chemin brut` (le %2F des projets GitLab est gardé).
    pub path: String,
    pub body: Value,
    pub headers: HashMap<String, String>,
}

/// Diagramme draw.io de la page 200 (macro telle que l'application draw.io l'écrit).
pub const FAKE_DRAWIO_MACRO: &str = r#"<ac:structured-macro ac:name="drawio" ac:schema-version="1" ac:macro-id="7f1c2a9e-0d3b-4c55-9a51-3e2f8a6b1c01"><ac:parameter ac:name="border">true</ac:parameter><ac:parameter ac:name="diagramName">archi</ac:parameter><ac:parameter ac:name="simpleViewer">false</ac:parameter><ac:parameter ac:name="width" /><ac:parameter ac:name="links">auto</ac:parameter><ac:parameter ac:name="tbstyle">top</ac:parameter><ac:parameter ac:name="lbox">true</ac:parameter><ac:parameter ac:name="diagramWidth">302</ac:parameter><ac:parameter ac:name="revision">1</ac:parameter></ac:structured-macro>"#;

/// Modèle du diagramme « archi » (stocké compressé, comme draw.io le fait).
pub const FAKE_DRAWIO_MODEL: &str = r#"<mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/><mxCell id="front" value="Front" style="rounded=1;whiteSpace=wrap;html=1;fillColor=#dae8fc;" vertex="1" parent="1"><mxGeometry x="0" y="0" width="120" height="60" as="geometry"/></mxCell><mxCell id="api" value="API" style="rounded=0;whiteSpace=wrap;html=1;" vertex="1" parent="1"><mxGeometry x="180" y="0" width="120" height="60" as="geometry"/></mxCell><mxCell id="e1" value="REST" style="edgeStyle=orthogonalEdgeStyle;html=1;" edge="1" parent="1" source="front" target="api"><mxGeometry relative="1" as="geometry"/></mxCell></root></mxGraphModel>"#;

pub fn fake_drawio_page() -> String {
    format!(
        r#"<h1>Architecture</h1><p>Intro du système.</p>{FAKE_DRAWIO_MACRO}<h2>Flux</h2><p>Statut : <ac:structured-macro ac:name="status"><ac:parameter ac:name="title">VALIDÉ</ac:parameter></ac:structured-macro></p><ac:structured-macro ac:name="toc" />"#
    )
}

#[derive(Debug, Clone)]
pub struct FakeAttachment {
    pub id: String,
    pub title: String,
    pub media_type: String,
    /// Contenu de chaque version (version n = index n - 1).
    pub versions: Vec<Vec<u8>>,
}

/// Page Confluence 200 (« Architecture », avec diagramme draw.io) et page 300 (diagramme inclus).
#[derive(Debug, Clone)]
pub struct FakeConfluence {
    pub storage: String,
    pub version: i64,
    pub attachments: Vec<FakeAttachment>,
    pub next_id: i64,
}

impl Default for FakeConfluence {
    fn default() -> Self {
        let file = format!(r#"<mxfile host="Confluence"><diagram id="p1" name="Vue">{}</diagram></mxfile>"#, crate::services::drawio::deflate(FAKE_DRAWIO_MODEL));
        FakeConfluence {
            storage: fake_drawio_page(),
            version: 7,
            attachments: vec![
                FakeAttachment { id: "att10".into(), title: "archi".into(), media_type: crate::services::drawio::MEDIA_TYPE.into(), versions: vec![file.into_bytes()] },
                FakeAttachment { id: "att11".into(), title: "archi.png".into(), media_type: "image/png".into(), versions: vec![b"\x89PNG".to_vec()] },
            ],
            next_id: 20,
        }
    }
}

impl FakeConfluence {
    pub fn attachment(&self, title: &str) -> Option<&FakeAttachment> { self.attachments.iter().find(|a| a.title == title) }
}

/// Fichier envoyé en multipart : nom, type de média, contenu.
pub fn parse_multipart(body: &[u8]) -> Option<(String, String, Vec<u8>)> {
    let text = String::from_utf8_lossy(body);
    let boundary = text.lines().next()?.trim().to_string();
    let part = text.split(boundary.as_str()).find(|p| p.contains("name=\"file\""))?;
    let name = regex::Regex::new(r#"filename="([^"]*)""#).unwrap().captures(part)?[1].to_string();
    let media = regex::Regex::new(r"Content-Type: ([^\r\n]+)").unwrap().captures(part)?[1].to_string();
    let content = part.split_once("\r\n\r\n")?.1;
    Some((name, media, content.strip_suffix("\r\n").unwrap_or(content).as_bytes().to_vec()))
}

pub struct FakeServices {
    pub url: String,
    pub requests: Arc<Mutex<Vec<Recorded>>>,
    pub confluence: Arc<Mutex<FakeConfluence>>,
    _server: TestServer,
}

impl FakeServices {
    pub fn clear(&self) { self.requests.lock().clear(); }
    pub fn last_write(&self) -> Option<Recorded> { self.requests.lock().iter().rev().find(|r| r.method != "GET").cloned() }
}

type Reply = Option<Resp>;

fn json_reply(v: Value) -> Reply { Some(Resp::Json(200, v)) }

/// Contenu de la pièce jointe `rapport.pdf` du ticket PAY-1.
pub const FAKE_ATTACHMENT: &[u8] = b"%PDF-1.4 rapport de test \x00\x01\x02";

fn gitlab(method: &str, path: &str, body: &Value, base: &str, query: &HashMap<String, String>) -> Reply {
    let project = json!({ "id": 42, "path_with_namespace": "grp/app", "name": "app", "default_branch": "main", "web_url": format!("{base}/gitlab/grp/app") });
    let p = "/api/v4/projects/grp%2Fapp";
    let mr = json!({
        "iid": 12, "title": "Paiement", "state": "opened", "source_branch": "feat", "target_branch": "main",
        "author": { "username": "amartin" }, "web_url": format!("{base}/gitlab/grp/app/-/merge_requests/12"),
        "diff_refs": { "base_sha": "b", "head_sha": "h", "start_sha": "s" },
    });
    let changes = json!([{ "old_path": "src/a.ts", "new_path": "src/a.ts", "diff": FAKE_DIFF }]);
    match (method, path) {
        ("GET", "/api/v4/user") => json_reply(json!({ "name": "Alex Martin", "username": "amartin" })),
        ("GET", "/api/v4/personal_access_tokens/self") => json_reply(json!({ "scopes": ["read_api"], "expires_at": null })),
        ("GET", "/api/v4/projects") => json_reply(json!([project])),
        ("GET", x) if x == p => json_reply(project),
        ("GET", x) if x == format!("{p}/merge_requests/12") => json_reply(mr),
        ("GET", x) if x == format!("{p}/merge_requests/12/diffs") => Some(Resp::Json(404, json!({ "message": "404 Not Found" }))),
        ("GET", x) if x == format!("{p}/merge_requests/12/changes") => json_reply(json!({ "changes": changes })),
        ("GET", x) if x == format!("{p}/merge_requests/12/versions") => {
            json_reply(json!([{ "id": 7, "head_commit_sha": "h", "base_commit_sha": "b", "start_commit_sha": "s" }]))
        }
        ("GET", x) if x == format!("{p}/merge_requests/12/versions/7") => json_reply(json!({ "diffs": changes })),
        ("POST", x) if x == format!("{p}/merge_requests/12/notes") => Some(Resp::Json(201, json!({ "id": 100, "body": body["body"] }))),
        ("POST", x) if x == format!("{p}/merge_requests/12/discussions") => {
            Some(Resp::Json(201, json!({ "id": "d1", "notes": [{ "id": 101, "body": body["body"], "position": body["position"] }] })))
        }
        ("PUT", x) if x == format!("{p}/merge_requests/12") => {
            // Réponse : la MR avec les champs modifiés (comme GitLab).
            let mut m = mr.clone();
            for (from, to) in [("title", "title"), ("target_branch", "target_branch"), ("description", "description")] {
                if !body[from].is_null() { m[to] = body[from].clone(); }
            }
            if body["state_event"] == json!("close") { m["state"] = json!("closed"); }
            if let Some(ids) = body["reviewer_ids"].as_array() {
                m["reviewers"] = json!(ids.iter().filter(|i| **i != json!(0)).map(|i| json!({ "id": i, "username": if *i == json!(7) { "bob" } else { "carla" } })).collect::<Vec<_>>());
            }
            json_reply(m)
        }
        ("GET", "/api/v4/users") => match query.get("username").map(String::as_str) {
            Some("bob") => json_reply(json!([{ "id": 7, "username": "bob" }])),
            Some("carla") => json_reply(json!([{ "id": 8, "username": "carla" }])),
            _ => json_reply(json!([])),
        },
        ("GET", x) if x == format!("{p}/jobs/5/trace") => {
            Some(Resp::Text(200, "section_start:1:build\r\u{1b}[0K\u{1b}[32;1mOK\u{1b}[0;m\nligne 2\nERREUR finale\n".into()))
        }
        _ => None,
    }
}

fn jira(method: &str, path: &str, body: &Value, base: &str) -> Reply {
    match (method, path) {
        ("GET", "/secure/attachment/10/rapport.pdf") => Some(Resp::Bytes(200, FAKE_ATTACHMENT.to_vec(), vec![("content-type".into(), "application/pdf".into())])),
        ("GET", "/secure/attachment/11/journal.log") => Some(Resp::Empty(302, vec![("location".into(), format!("{base}/jira/secure/attachment/11/journal.log.v2"))])),
        ("GET", "/secure/attachment/11/journal.log.v2") => Some(Resp::Bytes(200, b"ligne 1\nligne 2\n".to_vec(), vec![])),
        ("GET", "/rest/api/2/issue/PAY-2") => json_reply(json!({
            "key": "PAY-2",
            "fields": { "attachment": [
                { "id": "10", "filename": "rapport.pdf", "size": FAKE_ATTACHMENT.len(), "mimeType": "application/pdf", "content": format!("{base}/jira/secure/attachment/10/rapport.pdf") },
                { "id": "11", "filename": "../journal.log", "size": 16, "mimeType": "text/plain", "content": format!("{base}/jira/secure/attachment/11/journal.log") },
                { "id": "12", "filename": "ailleurs.txt", "size": 3, "mimeType": "text/plain", "content": "https://autre-serveur.example/fichier.txt" },
            ] },
        })),
        ("GET", "/rest/api/2/myself") => json_reply(json!({ "displayName": "Alex Martin", "name": "amartin" })),
        ("POST", "/rest/api/2/search") => json_reply(json!({
            "total": 1, "startAt": 0,
            "issues": [{ "key": "PAY-1", "fields": { "summary": "Paiement en double", "status": { "name": "Ouvert" } } }],
        })),
        ("GET", "/rest/api/2/issue/PAY-1") => json_reply(json!({
            "key": "PAY-1",
            "names": { "customfield_10010": "Criticité" },
            "fields": {
                "summary": "Paiement en double", "status": { "name": "Ouvert" }, "description": "h1. Contexte",
                "customfield_10010": { "value": "Haute" }, "customfield_10011": null,
                "comment": { "comments": [{ "id": "1", "author": { "displayName": "Bob", "name": "bob" }, "body": "Vu", "created": "2026-09-01" }] },
            },
        })),
        ("POST", "/rest/api/2/issue/PAY-1/comment") => Some(Resp::Json(201, json!({ "id": "555", "body": body["body"] }))),
        ("GET", "/rest/api/2/issue/PAY-1/transitions") => {
            json_reply(json!({ "transitions": [{ "id": "31", "name": "Démarrer", "to": { "name": "En cours" } }] }))
        }
        ("POST", "/rest/api/2/issue/PAY-1/transitions") => Some(Resp::Empty(204, vec![])),
        _ => None,
    }
}

fn confluence(method: &str, path: &str, body: &Value, authorized: bool, version: &AtomicI64) -> Reply {
    if (method, path) == ("GET", "/rest/api/user/current") {
        return json_reply(if authorized {
            json!({ "type": "known", "username": "amartin", "displayName": "Alex Martin" })
        } else {
            json!({ "type": "anonymous", "displayName": "Anonyme" })
        });
    }
    let page = |title: Value| json!({
        "id": "123", "type": "page", "title": title, "space": { "key": "DEV" },
        "version": { "number": version.load(Ordering::SeqCst), "when": "2026-09-20T10:00:00Z", "by": { "displayName": "Bob" } },
        "body": { "storage": { "value": "<h1>Déployer</h1><p>Lancer :</p><ac:structured-macro ac:name=\"code\"><ac:parameter ac:name=\"language\">bash</ac:parameter><ac:plain-text-body><![CDATA[make deploy ENV=prod]]></ac:plain-text-body></ac:structured-macro>" } },
        "_links": { "webui": "/display/DEV/D%C3%A9ploiement" },
    });
    match (method, path) {
        ("GET", "/rest/api/content/123") => json_reply(page(json!("Déploiement"))),
        ("PUT", "/rest/api/content/123") => {
            version.store(body["version"]["number"].as_i64().unwrap_or(0), Ordering::SeqCst);
            json_reply(page(body["title"].clone()))
        }
        ("POST", "/rest/api/content/123/label") => json_reply(json!({ "results": [] })),
        _ => None,
    }
}

fn att_json(a: &FakeAttachment) -> Value {
    json!({
        "id": a.id, "title": a.title, "version": { "number": a.versions.len() },
        "metadata": { "mediaType": a.media_type }, "extensions": { "mediaType": a.media_type, "fileSize": a.versions.last().map(Vec::len) },
        "_links": { "download": format!("/download/attachments/200/{}?version={}&api=v2", a.title, a.versions.len()) },
    })
}

/// Pages 200 (diagramme draw.io) et 300 (diagramme inclus depuis la 200).
fn confluence_drawio(method: &str, path: &str, body: &Value, raw: &[u8], query: &HashMap<String, String>, state: &Mutex<FakeConfluence>) -> Reply {
    let mut st = state.lock();
    let page = |st: &FakeConfluence| json!({
        "id": "200", "type": "page", "title": "Architecture", "space": { "key": "DEV" },
        "version": { "number": st.version, "when": "2026-12-01T10:00:00Z", "by": { "displayName": "Bob" } },
        "body": { "storage": { "value": st.storage } }, "_links": { "webui": "/display/DEV/Architecture" },
    });
    let decoded = percent_encoding::percent_decode_str(path).decode_utf8_lossy().to_string();
    match (method, decoded.as_str()) {
        ("GET", "/rest/api/content/200") => json_reply(page(&st)),
        ("PUT", "/rest/api/content/200") => {
            if body["version"]["number"].as_i64() != Some(st.version + 1) {
                return Some(Resp::Json(409, json!({ "message": "Version must be incremented on update." })));
            }
            st.version += 1;
            st.storage = body["body"]["storage"]["value"].as_str().unwrap_or_default().to_string();
            json_reply(page(&st))
        }
        ("POST", "/rest/api/content/200/label") | ("POST", "/rest/api/content/300/label") => json_reply(json!({ "results": [] })),
        ("GET", "/rest/api/content/300") => json_reply(json!({
            "id": "300", "type": "page", "title": "Vue globale", "space": { "key": "DEV" }, "version": { "number": 2 },
            "body": { "storage": { "value": r#"<p>Voir :</p><ac:structured-macro ac:name="inc-drawio" ac:schema-version="1"><ac:parameter ac:name="diagramName">archi</ac:parameter><ac:parameter ac:name="pageId">200</ac:parameter><ac:parameter ac:name="revision">1</ac:parameter></ac:structured-macro>"# } },
        })),
        ("GET", "/rest/api/content/200/child/attachment") | ("GET", "/rest/api/content/300/child/attachment") => {
            let on_200 = decoded.contains("/200/");
            let list: Vec<Value> = st.attachments.iter().filter(|a| on_200 && query.get("filename").is_none_or(|f| *f == a.title)).map(att_json).collect();
            json_reply(json!({ "results": list, "size": list.len() }))
        }
        ("POST", "/rest/api/content/200/child/attachment") => {
            let (name, media, data) = parse_multipart(raw)?;
            if st.attachment(&name).is_some() {
                return Some(Resp::Json(400, json!({ "message": format!("Cannot add a new attachment with same file name as an existing attachment: {name}") })));
            }
            st.next_id += 1;
            let a = FakeAttachment { id: format!("att{}", st.next_id), title: name, media_type: media, versions: vec![data] };
            let out = att_json(&a);
            st.attachments.push(a);
            json_reply(json!({ "results": [out], "size": 1 }))
        }
        ("DELETE", x) if x.starts_with("/rest/api/content/att") => {
            let id = x.trim_start_matches("/rest/api/content/").to_string();
            let before = st.attachments.len();
            st.attachments.retain(|a| a.id != id);
            if st.attachments.len() == before { return Some(Resp::Json(404, json!({ "message": "No content found" }))); }
            Some(Resp::Empty(204, vec![]))
        }
        ("POST", x) if x.starts_with("/rest/api/content/200/child/attachment/") && x.ends_with("/data") => {
            let id = x.trim_start_matches("/rest/api/content/200/child/attachment/").trim_end_matches("/data").to_string();
            let (_, media, data) = parse_multipart(raw)?;
            let a = st.attachments.iter_mut().find(|a| a.id == id)?;
            a.versions.push(data);
            a.media_type = media;
            json_reply(att_json(a))
        }
        ("GET", x) if x.starts_with("/download/attachments/200/") => {
            let name = x.trim_start_matches("/download/attachments/200/");
            let a = st.attachment(name)?;
            let v: usize = query.get("version").and_then(|v| v.parse().ok()).unwrap_or(a.versions.len());
            Some(Resp::Bytes(200, a.versions.get(v.checked_sub(1)?)?.clone(), vec![("content-type".into(), a.media_type.clone())]))
        }
        _ => None,
    }
}

fn rocketchat(method: &str, path: &str, body: &Value) -> Reply {
    match (method, path) {
        ("GET", "/api/v1/me") => json_reply(json!({ "name": "Alex Martin", "username": "amartin" })),
        ("GET", "/api/v1/subscriptions.get") => json_reply(json!({
            "update": [
                { "rid": "R1", "name": "general", "fname": "general", "t": "c", "unread": 2 },
                { "rid": "D1", "name": "bob", "t": "d" },
            ],
        })),
        ("GET", "/api/v1/channels.history") => json_reply(json!({
            "messages": [{ "_id": "M1", "msg": "Bonjour", "u": { "username": "bob" }, "ts": "2026-09-25T08:00:00Z" }],
        })),
        ("POST", "/api/v1/chat.postMessage") => json_reply(json!({
            "success": true,
            "message": { "_id": "M9", "rid": if body["roomId"].is_null() { json!("D1") } else { body["roomId"].clone() }, "msg": body["text"] },
        })),
        _ => None,
    }
}

pub async fn start_fake_services() -> FakeServices {
    let requests: Arc<Mutex<Vec<Recorded>>> = Arc::default();
    let base: Arc<Mutex<String>> = Arc::default();
    let version = Arc::new(AtomicI64::new(4));
    let drawio: Arc<Mutex<FakeConfluence>> = Arc::default();
    let h = {
        let (requests, base, drawio) = (requests.clone(), base.clone(), drawio.clone());
        handler(move |r: Req| {
            let (requests, base, version, drawio) = (requests.clone(), base.lock().clone(), version.clone(), drawio.clone());
            async move {
                let body: Value = if r.body.is_empty() {
                    Value::Null
                } else {
                    serde_json::from_slice(&r.body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&r.body).into()))
                };
                let mut parts = r.raw_path.splitn(3, '/').skip(1);
                let service = parts.next().unwrap_or_default().to_string();
                let path = format!("/{}", parts.next().unwrap_or_default());
                let method = r.method.clone();
                requests.lock().push(Recorded { method: method.clone(), path: format!("/{service}{path}"), body: body.clone(), headers: r.headers.clone() });
                let auth = r.header("authorization").unwrap_or_default().to_string();
                let reply = match service.as_str() {
                    "gitlab" | "jira" => {
                        let expected = if service == "gitlab" { GITLAB_TOKEN } else { JIRA_TOKEN };
                        if auth != format!("Bearer {expected}") {
                            Some(Resp::Json(401, json!({ "message": "401 Unauthorized" })))
                        } else if service == "gitlab" {
                            gitlab(&method, &path, &body, &base, &r.query)
                        } else {
                            jira(&method, &path, &body, &base)
                        }
                    }
                    "confluence" if auth == format!("Bearer {CONFLUENCE_TOKEN}") => {
                        confluence_drawio(&method, &path, &body, &r.body, &r.query, &drawio).or_else(|| confluence(&method, &path, &body, true, &version))
                    }
                    "confluence" => confluence(&method, &path, &body, false, &version),
                    "chat" => {
                        if r.header("x-auth-token") != Some(ROCKETCHAT_TOKEN) || r.header("x-user-id") != Some(ROCKETCHAT_USER) {
                            Some(Resp::Json(401, json!({ "status": "error", "message": "You must be logged in to do this." })))
                        } else {
                            rocketchat(&method, &path, &body)
                        }
                    }
                    _ => None,
                };
                reply.unwrap_or_else(|| Resp::Json(404, json!({ "message": format!("Pas de route : {method} {path}") })))
            }
        })
    };
    let server = start(0, None, h).await;
    *base.lock() = server.url.clone();
    FakeServices { url: server.url.clone(), requests, confluence: drawio, _server: server }
}
