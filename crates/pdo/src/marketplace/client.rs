//! Reading what a Source publishes: its index, its READMEs, its files. The
//! addresses of GitHub's API and of its raw files are parameters
//! (`PDO_EXTENSION_SOURCE_API`, `PDO_EXTENSION_SOURCE_RAW`) so the tests read a
//! fake Source on localhost.
//!
//! The token of a private Source is presented to the host that serves the
//! index (for a private GitHub repository: the API), never to another one a
//! file address names.

use std::fmt;
use std::time::Duration;

use reqwest::Url;

use super::address::{is_loopback, same_host, SourceAddress};

pub const DEFAULT_API: &str = "https://api.github.com";
pub const DEFAULT_RAW: &str = "https://raw.githubusercontent.com";
/// The environment variable that points the GitHub Sources at another API.
pub const API_ENV: &str = "PDO_EXTENSION_SOURCE_API";
/// The environment variable that points the public GitHub Sources at another
/// host for raw files.
pub const RAW_ENV: &str = "PDO_EXTENSION_SOURCE_RAW";

/// The fixed path of the index in a GitHub repository, on its default branch.
pub const INDEX_PATH: &str = "pdo-index.json";

/// The token an Administrator entered for a private Source. It prints as
/// nothing: it never reaches a log, an error or an answer.
#[derive(Clone, PartialEq, Eq)]
pub struct Token(String);

impl Token {
    pub fn new(value: impl Into<String>) -> Option<Self> {
        let value = value.into().trim().to_string();
        (!value.is_empty()).then_some(Self(value))
    }

    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Token(…)")
    }
}

/// Why a Source could not be read or a file downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    Unreachable(String),
    /// `401`: no token, or a token the host refuses.
    Unauthorized,
    /// `403` that is not a rate limit: the token cannot read this.
    Forbidden,
    NotFound,
    RateLimited,
    /// The index (or a file) was read but is not what PDO reads.
    Other(String),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Unreachable(why) => write!(f, "The Source could not be reached: {why}"),
            ReadError::Unauthorized => write!(
                f,
                "The Source refused the token (401): replace it with a valid one"
            ),
            ReadError::Forbidden => write!(
                f,
                "The Source refused access (403): the token cannot read it"
            ),
            ReadError::NotFound => write!(
                f,
                "The Source has no index here, or the token cannot see it (404)"
            ),
            ReadError::RateLimited => write!(
                f,
                "The Source's rate limit is reached: read it again later, or add a token"
            ),
            ReadError::Other(why) => write!(f, "{why}"),
        }
    }
}

const LARGEST_INDEX: u64 = 8 << 20;
const LARGEST_README: u64 = 2 << 20;
const LARGEST_FILE: u64 = 1 << 30;

#[derive(Clone)]
pub struct SourceClient {
    api: String,
    raw: String,
    http: reqwest::Client,
}

impl SourceClient {
    pub fn new(api: impl Into<String>, raw: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .user_agent("pdo-extension-marketplace")
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(120))
            .build()
            .unwrap_or_default();
        Self {
            api: api.into().trim_end_matches('/').to_string(),
            raw: raw.into().trim_end_matches('/').to_string(),
            http,
        }
    }

    pub fn from_env() -> Self {
        Self::new(
            std::env::var(API_ENV).unwrap_or_else(|_| DEFAULT_API.to_string()),
            std::env::var(RAW_ENV).unwrap_or_else(|_| DEFAULT_RAW.to_string()),
        )
    }

    /// The address of the index file of `source`, and whether reading it needs
    /// GitHub's API (a private repository) rather than a plain GET.
    fn index_request(
        &self,
        source: &SourceAddress,
        token: Option<&Token>,
    ) -> Result<Url, ReadError> {
        let url = match source {
            SourceAddress::Index(url) => url.to_string(),
            // Public: the raw file, without the API's quota. Private: the API, with the token.
            SourceAddress::Github(repo) if token.is_some() => {
                format!("{}/repos/{repo}/contents/{INDEX_PATH}", self.api)
            }
            SourceAddress::Github(repo) => format!("{}/{repo}/HEAD/{INDEX_PATH}", self.raw),
        };
        Url::parse(&url).map_err(|e| ReadError::Other(format!("`{url}` is not an address: {e}")))
    }

    /// How `source` is read: its token and the address of its index, the one
    /// host the token is presented to.
    pub fn access(&self, source: &SourceAddress, token: Option<Token>) -> Access {
        let index = self.index_request(source, token.as_ref()).ok();
        Access { token, index }
    }

    /// The bytes of the index of `source`.
    pub async fn index(
        &self,
        source: &SourceAddress,
        token: Option<&Token>,
    ) -> Result<Vec<u8>, ReadError> {
        let url = self.index_request(source, token)?;
        let mut request = self.http.get(url);
        if let Some(token) = token {
            request = request.bearer_auth(token.reveal());
            if matches!(source, SourceAddress::Github(_)) {
                request = request.header("accept", "application/vnd.github.raw+json");
            }
        }
        read_limited(request, LARGEST_INDEX, "the index").await
    }

    /// A file of the Source (an executable, a bundle) at `url`, at most
    /// `largest` bytes. The token goes along only when `url` is on the host
    /// that serves the index.
    pub async fn file(
        &self,
        url: &Url,
        access: &Access,
        largest: u64,
    ) -> Result<Vec<u8>, ReadError> {
        self.fetch(
            url,
            access,
            largest.min(LARGEST_FILE),
            "application/octet-stream",
        )
        .await
    }

    async fn fetch(
        &self,
        url: &Url,
        access: &Access,
        largest: u64,
        accept: &str,
    ) -> Result<Vec<u8>, ReadError> {
        let mut request = self.http.get(url.clone());
        if let Some(token) = access.token_for(url) {
            // GitHub's API serves a Release asset's bytes, or a file's raw text,
            // only when asked to.
            request = request.bearer_auth(token.reveal()).header("accept", accept);
        }
        read_limited(request, largest, "the file").await
    }

    /// A README: text, with a smaller limit than a file.
    pub async fn readme(&self, url: &Url, access: &Access) -> Result<Option<String>, ReadError> {
        match self
            .fetch(
                url,
                access,
                LARGEST_README,
                "application/vnd.github.raw+json",
            )
            .await
        {
            Ok(bytes) => Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(ReadError::NotFound) => Ok(None),
            Err(other) => Err(other),
        }
    }
}

/// What reading one Source needs: its token, and the address of its index.
pub struct Access {
    token: Option<Token>,
    index: Option<Url>,
}

impl Access {
    /// The token, for a request to `url`: only on the host of the index.
    fn token_for(&self, url: &Url) -> Option<&Token> {
        let index = self.index.as_ref()?;
        self.token.as_ref().filter(|_| same_host(url, index))
    }

    /// The index is read on this machine (a fake Source in a test or a demo):
    /// its files may be plain http to this machine too.
    pub fn local(&self) -> bool {
        self.index.as_ref().is_some_and(is_loopback)
    }
}

async fn read_limited(
    request: reqwest::RequestBuilder,
    largest: u64,
    what: &str,
) -> Result<Vec<u8>, ReadError> {
    let response = judge(request.send().await.map_err(unreachable)?)?;
    if response.content_length().is_some_and(|n| n > largest) {
        return Err(ReadError::Other(format!(
            "{what} announces more than {largest} bytes: too large"
        )));
    }
    let bytes = response.bytes().await.map_err(unreachable)?;
    if bytes.len() as u64 > largest {
        return Err(ReadError::Other(format!(
            "{what} is larger than {largest} bytes: too large"
        )));
    }
    Ok(bytes.to_vec())
}

fn unreachable(e: reqwest::Error) -> ReadError {
    // `without_url`: a request's address can carry what the Administrator typed.
    ReadError::Unreachable(e.without_url().to_string())
}

fn judge(response: reqwest::Response) -> Result<reqwest::Response, ReadError> {
    use reqwest::StatusCode;
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    Err(match status {
        StatusCode::UNAUTHORIZED => ReadError::Unauthorized,
        StatusCode::NOT_FOUND => ReadError::NotFound,
        StatusCode::TOO_MANY_REQUESTS => ReadError::RateLimited,
        StatusCode::FORBIDDEN
            if response
                .headers()
                .get("x-ratelimit-remaining")
                .is_some_and(|v| v == "0") =>
        {
            ReadError::RateLimited
        }
        StatusCode::FORBIDDEN => ReadError::Forbidden,
        other => ReadError::Other(format!("The Source answered {other}")),
    })
}
