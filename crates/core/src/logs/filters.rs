//! Filtres par champ (panneau Filtres) : mêmes règles que `ui/src/app/logs/log-filters.ts`,
//! pour que « Historique filtré » écrive les lignes que l'interface afficherait.

use super::parser::get_field_deep;
use super::{LogEntry, Matcher, SearchOptions, json_text};
use crate::config::StoredFilterRule;
use serde::Deserialize;
use serde_json::Value;
use std::borrow::Cow;

/// Un filtre actif : ses règles et leur propre combinaison.
#[derive(Debug, Clone, Deserialize)]
pub struct LogFilter {
    pub rules: Vec<StoredFilterRule>,
    /// `all` : toutes les règles (ET) ; absent ou `any` : au moins une (OU).
    #[serde(default)]
    pub join: Option<String>,
}

enum Test {
    Exact(String),
    Contains(String),
    Regex(Matcher),
}

struct CompiledRule {
    field: String,
    case_sensitive: bool,
    test: Test,
}

pub struct CompiledFilter {
    only: Vec<CompiledRule>,
    hide: Vec<CompiledRule>,
    all: bool,
}

/// Valeur d'un champ, en texte ; `None` si absent ou nul.
fn field_value<'a>(entry: &'a LogEntry, field: &str) -> Option<Cow<'a, str>> {
    match field {
        "@line" => return Some(Cow::Borrowed(&entry.text)),
        "@message" | "" => return Some(Cow::Borrowed(&entry.parsed.message)),
        _ => {}
    }
    match get_field_deep(entry.parsed.json.as_ref()?, field)? {
        Value::Null => None,
        Value::String(s) => Some(Cow::Owned(s)),
        // Comme en JavaScript : `1.0` s'écrit « 1 ».
        Value::Number(n) if n.is_f64() => Some(Cow::Owned(n.as_f64().unwrap_or_default().to_string())),
        other => Some(Cow::Owned(json_text(&other))),
    }
}

impl CompiledRule {
    /// Un champ absent ne correspond jamais.
    fn matches(&self, entry: &LogEntry) -> bool {
        let Some(value) = field_value(entry, &self.field) else { return false };
        let folded = || if self.case_sensitive { value.clone() } else { Cow::Owned(value.to_lowercase()) };
        match &self.test {
            Test::Exact(v) => folded() == v.as_str(),
            Test::Contains(v) => folded().contains(v.as_str()),
            Test::Regex(m) => m.test(&value),
        }
    }
}

impl CompiledFilter {
    fn accepts(&self, entry: &LogEntry) -> bool {
        let matches = |rules: &[CompiledRule]| if self.all { rules.iter().all(|r| r.matches(entry)) } else { rules.iter().any(|r| r.matches(entry)) };
        (self.only.is_empty() || matches(&self.only)) && (self.hide.is_empty() || !matches(&self.hide))
    }
}

/// Compile les règles actives. Expression régulière invalide : erreur, plutôt qu'un fichier
/// présenté comme filtré alors qu'une règle a été ignorée.
pub fn compile_filters(filters: &[LogFilter]) -> anyhow::Result<Vec<CompiledFilter>> {
    filters
        .iter()
        .map(|f| {
            let mut compiled = CompiledFilter { only: vec![], hide: vec![], all: f.join.as_deref() == Some("all") };
            for r in f.rules.iter().filter(|r| r.enabled && !r.value.is_empty()) {
                let value = || if r.case_sensitive { r.value.clone() } else { r.value.to_lowercase() };
                let test = match r.mode.as_str() {
                    "exact" => Test::Exact(value()),
                    "contains" => Test::Contains(value()),
                    "regex" => match Matcher::build(&SearchOptions { text: r.value.clone(), regex: true, case_sensitive: r.case_sensitive })? {
                        Some(m) => Test::Regex(m),
                        None => continue,
                    },
                    other => anyhow::bail!("Comparaison inconnue dans un filtre : {other}"),
                };
                let rule = CompiledRule { field: r.field.clone(), case_sensitive: r.case_sensitive, test };
                match r.action.as_str() {
                    "only" => compiled.only.push(rule),
                    "hide" => compiled.hide.push(rule),
                    other => anyhow::bail!("Action inconnue dans un filtre : {other}"),
                }
            }
            Ok(compiled)
        })
        .collect()
}

/// Une ligne doit passer chaque filtre actif.
pub fn filters_accept(entry: &LogEntry, filters: &[CompiledFilter]) -> bool {
    filters.iter().all(|f| f.accepts(entry))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logs::LogLine;
    use serde_json::json;

    /// Lignes gardées parmi : /health info, /api/pay error, texte simple.
    fn shown(filters: Value) -> Vec<bool> {
        let filters = compile_filters(&serde_json::from_value::<Vec<LogFilter>>(filters).unwrap()).unwrap();
        [r#"{"level":"info","msg":"ok","path":"/health","ms":1.0}"#, r#"{"level":"error","msg":"boom","path":"/api/pay","http":"{\"code\":500}"}"#, "texte simple sans json"]
            .iter()
            .map(|t| filters_accept(&LogEntry::new(LogLine { text: t.to_string(), ..Default::default() }, &Default::default()), &filters))
            .collect()
    }

    fn rule(field: &str, mode: &str, value: &str, action: &str) -> Value {
        json!({ "enabled": true, "field": field, "mode": mode, "value": value, "caseSensitive": false, "action": action })
    }

    #[test]
    fn memes_regles_que_l_interface() {
        assert_eq!(shown(json!([])), [true, true, true]);
        assert_eq!(shown(json!([{ "rules": [rule("path", "exact", "/HEALTH", "hide")] }])), [false, true, true]);
        assert_eq!(shown(json!([{ "rules": [rule("path", "regex", "^/api/", "only")] }])), [false, true, false]);
        assert_eq!(shown(json!([{ "rules": [rule("@message", "contains", "simple", "only")] }])), [false, false, true]);
        assert_eq!(shown(json!([{ "rules": [rule("http.code", "exact", "500", "only")] }])), [false, true, false], "JSON imbriqué");
        assert_eq!(shown(json!([{ "rules": [rule("ms", "exact", "1", "only")] }])), [true, false, false], "nombre écrit comme en JavaScript");
        // Masquer l'emporte sur garder.
        assert_eq!(shown(json!([{ "rules": [rule("@line", "contains", "level", "only"), rule("level", "exact", "error", "hide")] }])), [true, false, false]);
    }

    #[test]
    fn ou_et_dans_un_filtre_et_filtres_cumules() {
        let (health, error) = (rule("path", "exact", "/health", "only"), rule("level", "exact", "error", "only"));
        assert_eq!(shown(json!([{ "rules": [health, error] }])), [true, true, false]);
        assert_eq!(shown(json!([{ "rules": [health, error], "join": "all" }])), [false, false, false]);
        assert_eq!(shown(json!([{ "rules": [health, error] }, { "rules": [error] }])), [false, true, false], "chaque filtre s'applique");
    }

    #[test]
    fn regles_ignorees_ou_invalides() {
        let mut off = rule("path", "exact", "/health", "hide");
        off["enabled"] = json!(false);
        assert_eq!(shown(json!([{ "rules": [off, rule("path", "contains", "", "only")] }])), [true, true, true]);
        let bad: Vec<LogFilter> = serde_json::from_value(json!([{ "rules": [rule("path", "regex", "(", "hide")] }])).unwrap();
        assert!(compile_filters(&bad).err().unwrap().to_string().contains("Expression régulière invalide"));
    }
}
