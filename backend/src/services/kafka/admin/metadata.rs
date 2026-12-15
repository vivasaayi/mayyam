use rdkafka::{admin::AdminClient, client::DefaultClientContext, metadata::Metadata, ClientConfig};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::Semaphore;

static READS: Semaphore = Semaphore::const_new(4);
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug)]
pub(super) enum ReadError {
    Missing,
    Busy,
    Broker,
}

async fn read<T: Send + 'static>(
    mut config: ClientConfig,
    operation: impl FnOnce(&AdminClient<DefaultClientContext>) -> Result<T, ReadError> + Send + 'static,
) -> Result<T, ReadError> {
    // Keep the permit in the blocking task even if the caller disconnects.
    let permit = READS.try_acquire().map_err(|_| ReadError::Busy)?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        config.set("allow.auto.create.topics", "false");
        let client = config.create().map_err(|_| ReadError::Broker)?;
        operation(&client)
    })
    .await
    .map_err(|_| ReadError::Broker)?
}

pub(super) async fn cluster(config: ClientConfig) -> Result<Metadata, ReadError> {
    read(config, |admin| {
        admin
            .inner()
            .fetch_metadata(None, TIMEOUT)
            .map_err(|_| ReadError::Broker)
    })
    .await
}

pub(super) async fn topic_details(config: ClientConfig, name: String) -> Result<Value, ReadError> {
    // A named metadata lookup can create the topic on older brokers.
    let metadata = cluster(config).await?;
    let topic = metadata
        .topics()
        .iter()
        .find(|t| t.name() == name)
        .ok_or(ReadError::Missing)?;
    if topic.error().is_some() {
        return Err(ReadError::Broker);
    }
    let partitions = topic
        .partitions()
        .iter()
        .map(|p| {
            json!({
                "id":p.id(), "leader":p.leader(), "replicas":p.replicas(), "isr":p.isr(),
                "error":p.error().map(|e|format!("{e:?}")), "offsets":null
            })
        })
        .collect::<Vec<_>>();
    Ok(json!({"name":name, "partitions":partitions,"configs":null}))
}

pub(super) async fn groups(
    config: ClientConfig,
    id: Option<String>,
) -> Result<Vec<Value>, ReadError> {
    read(config, move |admin| {
        let result = admin.inner().fetch_group_list(id.as_deref(), TIMEOUT).map_err(|_|ReadError::Broker)?;
        Ok(result.groups().iter().filter(|group| id.as_ref().is_none_or(|name| group.name()==name))
            .map(|group| {
                let mut item = json!({"group_id":group.name(),"state":group.state(),"protocol":group.protocol(),
                    "protocol_type":group.protocol_type(),"members":group.members().len()});
                if id.is_some() {
                    item["members"] = Value::Array(group.members().iter().map(|m|
                        json!({"id":m.id(),"client_id":m.client_id(),"client_host":m.client_host()})
                    ).collect());
                }
                item
            }).collect())
    }).await
}
#[cfg(test)]
mod tests {
    use super::*;
    use rdkafka::mocking::MockCluster;

    #[tokio::test]
    async fn reads_partition_evidence_and_never_creates_absent_topics() {
        let broker = MockCluster::new(2).unwrap();
        broker.create_topic("orders", 3, 2).unwrap();
        let mut config = ClientConfig::new();
        config.set("bootstrap.servers", broker.bootstrap_servers());
        let topic = topic_details(config.clone(), "orders".into())
            .await
            .unwrap();
        let partitions = topic["partitions"].as_array().unwrap();
        assert_eq!(partitions.len(), 3);
        assert_eq!(partitions[0]["replicas"].as_array().unwrap().len(), 2);
        assert!(matches!(
            topic_details(config.clone(), "absent".into()).await,
            Err(ReadError::Missing)
        ));
        assert!(matches!(
            topic_details(config, "absent".into()).await,
            Err(ReadError::Missing)
        ));
    }
}
