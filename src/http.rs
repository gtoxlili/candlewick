//! HTTP requests to market-data services, through reqwest. They take the same
//! route as the websockets: `net` picks the system proxy per host, and a proxy
//! that is configured but not running is skipped, as `net::connect` skips it.

use std::{error::Error as _, io, sync::LazyLock, time::Duration};

use reqwest::{Client, Proxy, RequestBuilder, Response, Url};
use serde::de::DeserializeOwned;

use crate::net;

struct Clients {
    /// Follows the system proxy settings, looked up per request.
    routed: Client,
    /// For when the configured proxy refuses connections.
    direct: Client,
}

static CLIENTS: LazyLock<Clients> = LazyLock::new(|| Clients {
    routed: builder()
        .proxy(system_proxy())
        .build()
        .expect("HTTP client with a preconfigured TLS setup"),
    direct: builder().no_proxy().build().expect("HTTP client with a preconfigured TLS setup"),
});

/// The system proxy, looked up per request. reqwest would skip a proxy URL it
/// cannot parse without a word and go direct; this at least says so.
pub fn system_proxy() -> Proxy {
    Proxy::custom(|url| {
        let proxy = net::proxy_url(url.host_str()?)?;
        Url::parse(&proxy)
            .inspect_err(|e| log::warn!("proxy unusable ({e}), connecting directly"))
            .ok()
    })
}

fn builder() -> reqwest::ClientBuilder {
    Client::builder()
        .use_preconfigured_tls(net::tls_client_config())
        .user_agent(concat!("Candlewick/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(10))
        // Paging back through candles makes runs of requests to one host.
        .pool_idle_timeout(Duration::from_secs(30))
        .pool_max_idle_per_host(1)
}

/// Said in the app's language when shown.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", t!("error.timeout"))]
    Timeout,
    #[error("{}", t!("error.unreachable"))]
    Connect,
    #[error("{}", status(.0))]
    Status(u16),
    /// 429, with the seconds the server asked to wait, if it said.
    #[error("{}", t!("error.tooManyRequests"))]
    Throttled(Option<u64>),
    #[error("{}", t!("error.badFormat"))]
    Format,
    #[error("{}", t!("error.network"))]
    Other,
}

fn status(code: &u16) -> String {
    t!("error.httpStatus", status = code)
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        // A request error can include its full signed URL. Only the
        // normalized category and HTTP status belong in diagnostic logs.
        let failure = if e.is_timeout() {
            Self::Timeout
        } else if e.is_connect() {
            Self::Connect
        } else if e.is_decode() {
            Self::Format
        } else if let Some(status) = e.status() {
            Self::Status(status.as_u16())
        } else {
            Self::Other
        };
        log::debug!("http: {failure:?}");
        failure
    }
}

/// Sends the request `build` makes, again without the proxy if the configured
/// one refuses the connection.
pub async fn send(build: impl Fn(&Client) -> RequestBuilder) -> Result<Response, Error> {
    #[cfg(feature = "test-support")]
    if crate::test_support::offline() {
        return Err(Error::Connect);
    }
    let clients = &*CLIENTS;
    match build(&clients.routed).send().await {
        Err(e) if proxy_refused(&e) => {
            log::warn!("proxy refused the connection, retrying directly");
            Ok(build(&clients.direct).send().await?)
        }
        result => Ok(result?),
    }
}

/// GETs `url` and parses its JSON body; other statuses than 2xx fail.
pub async fn get_json<T: DeserializeOwned>(url: &str) -> Result<T, Error> {
    get_json_with(url, &[]).await
}

/// [`get_json`] with request headers.
pub async fn get_json_with<T: DeserializeOwned>(
    url: &str,
    headers: &[(&str, &str)],
) -> Result<T, Error> {
    let response = send(|client| {
        headers.iter().fold(client.get(url), |request, (name, value)| request.header(*name, *value))
    })
    .await?;
    Ok(checked(response)?.json().await?)
}

/// Apply the same status and Retry-After handling to non-JSON and POST reads.
pub fn checked(response: Response) -> Result<Response, Error> {
    let status = response.status();
    if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        let retry_after = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse().ok());
        return Err(Error::Throttled(retry_after));
    }
    if !status.is_success() {
        return Err(Error::Status(status.as_u16()));
    }
    Ok(response)
}

/// The connection was refused while a proxy was configured for the host.
fn proxy_refused(error: &reqwest::Error) -> bool {
    let proxied = error.url().and_then(|url| url.host_str()).and_then(net::proxy_url).is_some();
    let mut source = error.source();
    while let Some(cause) = source {
        if let Some(io) = cause.downcast_ref::<io::Error>() {
            return proxied && io.kind() == io::ErrorKind::ConnectionRefused;
        }
        source = cause.source();
    }
    false
}
