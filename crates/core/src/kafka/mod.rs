//! Kafka : test de connexion, liste des topics, lecture (voir `streams::kafka`).

pub mod client;
pub mod decode;
pub mod scram;

use crate::config::KafkaConnection;
use crate::error::SourceError;
use crate::rancher::SourceNode;
use client::{Client, Options};

pub fn client(connection: &KafkaConnection, secret: &str) -> Client {
    Client::new(Options::of(connection, secret))
}

fn err(connection: &KafkaConnection) -> impl Fn(client::KafkaError) -> SourceError + '_ {
    move |e| client::to_source_error(&e, &connection.brokers)
}

/// Test : brokers et topics visibles, puis Schema Registry s'il est configuré.
pub async fn test(connection: &KafkaConnection, secret: &str) -> Result<String, SourceError> {
    let c = client(connection, secret);
    let meta = c.metadata(None).await.map_err(err(connection))?;
    let topics = meta.topics.iter().filter(|t| !t.internal).count();
    let mut summary = format!("{} broker(s), {topics} topic(s)", meta.brokers.len());
    if let Some(r) = &connection.registry {
        let subjects = decode::SchemaRegistry::new(&r.url, &r.tls).check().await?;
        summary.push_str(&format!(", Schema Registry OK ({subjects} sujet(s))"));
    }
    Ok(summary)
}

/// Topics (hors internes `__…`), triés, avec leur nombre de partitions.
pub async fn list_topics(connection: &KafkaConnection, secret: &str) -> Result<Vec<SourceNode>, SourceError> {
    let meta = client(connection, secret).metadata(None).await.map_err(err(connection))?;
    let mut topics: Vec<SourceNode> = meta
        .topics
        .into_iter()
        .filter(|t| !t.name.starts_with("__") && !t.internal)
        .map(|t| SourceNode { id: t.name, kind: "topic", expandable: false, partitions: Some(t.partitions.len() as u64), ..Default::default() })
        .collect();
    topics.sort_by(|a, b| crate::text::locale_cmp(&a.id, &b.id));
    Ok(topics)
}

/// Offsets d'une partition côté broker : `start` = plus ancien offset encore présent,
/// `end` = prochain offset écrit (dernier message = `end - 1`).
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct PartitionOffsets {
    pub partition: i32,
    pub leader: i32,
    pub start: i64,
    pub end: i64,
    /// Messages présents (`end - start`).
    pub messages: i64,
}

/// Offsets de début et de fin de chaque partition d'un topic, triés par partition.
pub async fn partition_offsets(connection: &KafkaConnection, secret: &str, topic: &str) -> Result<Vec<PartitionOffsets>, SourceError> {
    let c = client(connection, secret);
    let meta = c.metadata(Some(&[topic.to_string()])).await.map_err(err(connection))?;
    let info = meta.topics.into_iter().find(|t| t.name == topic).filter(|t| t.error == 0 && !t.partitions.is_empty())
        .ok_or_else(|| SourceError::new(crate::error::ErrorCode::NotFound, format!("Topic {topic} introuvable.")))?;
    let parts: Vec<(i32, i32)> = info.partitions.clone();
    let end = c.list_offsets(topic, &parts, -1).await.map_err(err(connection))?;
    let start = c.list_offsets(topic, &parts, -2).await.map_err(err(connection))?;
    let mut out: Vec<PartitionOffsets> = parts
        .into_iter()
        .map(|(partition, leader)| {
            let (s, e) = (start.get(&partition).copied().unwrap_or(0), end.get(&partition).copied().unwrap_or(0));
            PartitionOffsets { partition, leader, start: s, end: e, messages: (e - s).max(0) }
        })
        .collect();
    out.sort_by_key(|p| p.partition);
    Ok(out)
}

