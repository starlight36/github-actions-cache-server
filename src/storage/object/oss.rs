//! Native Alibaba Cloud OSS storage and URL signing through the same operator.
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use object_store::path::Path;
use object_store::signer::{Method, Signer, Url};
use object_store::{Error, ObjectStore, Result};
use object_store_opendal::OpendalStore;
use opendal::services::Oss;
use opendal::{Executor, HttpTransporter, OperationContext, Operator};
use opendal_executor_tokio::TokioExecutor;
use opendal_http_transport_reqwest::ReqwestTransport;

#[derive(Debug)]
struct OssSigner(Operator);

fn error(source: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> Error {
    Error::Generic {
        store: "OSS",
        source: source.into(),
    }
}

fn builder(bucket: &str, endpoint: &str) -> Oss {
    Oss::default()
        .bucket(bucket)
        .addressing_style("virtual")
        .endpoint(endpoint)
}

pub(super) fn build(
    bucket: &str,
    endpoint: &str,
) -> Result<(Arc<dyn ObjectStore>, Arc<dyn Signer>)> {
    // Keep connections on this server's Tokio runtime, even when multiple
    // cache servers with independent lifetimes share a process.
    let client = reqwest::Client::builder()
        .read_timeout(super::READ_TIMEOUT)
        .build()
        .map_err(error)?;
    let context = OperationContext::new()
        .with_executor(Executor::with(TokioExecutor::default()))
        .with_http_transport(HttpTransporter::new(ReqwestTransport::new(client)));
    let op = Operator::new(builder(bucket, endpoint))
        .map_err(error)?
        .with_context(context);
    Ok((
        Arc::new(OpendalStore::new(op.clone())),
        Arc::new(OssSigner(op)),
    ))
}

#[async_trait]
impl Signer for OssSigner {
    async fn signed_url(&self, method: Method, path: &Path, expires_in: Duration) -> Result<Url> {
        let request = match method {
            Method::GET => self.0.presign_read(path.as_ref(), expires_in).await,
            Method::PUT => self.0.presign_write(path.as_ref(), expires_in).await,
            _ => {
                return Err(Error::NotSupported {
                    source: "OSS cache signing supports GET and PUT only".into(),
                });
            }
        }
        .map_err(error)?;

        // Cache clients receive only a URL. Host is derived from it by the HTTP client.
        if request.header().keys().any(|key| key != "host") {
            return Err(error("OSS presign requires additional headers"));
        }
        Url::parse(&request.uri().to_string()).map_err(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn signs_both_methods_with_temporary_credentials() {
        for (endpoint, host) in [
            (
                "https://oss-cn-beijing-internal.aliyuncs.com",
                "cache-test.oss-cn-beijing-internal.aliyuncs.com",
            ),
            (
                "https://oss-cn-beijing.aliyuncs.com",
                "cache-test.oss-cn-beijing.aliyuncs.com",
            ),
        ] {
            let op = Operator::new(
                builder("cache-test", endpoint)
                    .access_key_id("sample-id")
                    .access_key_secret("sample-secret")
                    .security_token("test+/token=")
                    .disable_config_load(),
            )
            .unwrap();
            let signer = OssSigner(op);
            let path = Path::from("gh-actions-cache/abc/parts/0");
            for method in [Method::GET, Method::PUT] {
                let url = signer
                    .signed_url(method, &path, Duration::from_secs(600))
                    .await
                    .unwrap();
                assert_eq!(url.scheme(), "https");
                assert_eq!(url.host_str(), Some(host));
                assert_eq!(url.path(), "/gh-actions-cache/abc/parts/0");
                assert!(url.query_pairs().any(|(_, v)| v == "test+/token="));
                assert!(
                    url.query_pairs()
                        .any(|(k, _)| k.to_ascii_lowercase().ends_with("signature"))
                );
            }
            signer
                .signed_url(Method::DELETE, &path, Duration::from_secs(1))
                .await
                .unwrap_err();
        }
    }
}
