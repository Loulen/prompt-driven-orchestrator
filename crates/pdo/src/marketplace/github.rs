//! Reading a GitHub repository's Releases, and downloading their assets. The
//! API's address is a parameter (`PDO_EXTENSION_SOURCE_API`) so the tests read
//! a fake Source on localhost.

use std::fmt;
use std::time::Duration;

use serde::Deserialize;

pub const DEFAULT_API: &str = "https://api.github.com";
/// The environment variable that points the Sources at another API.
pub const API_ENV: &str = "PDO_EXTENSION_SOURCE_API";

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

/// Why a Source could not be read or an asset downloaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    Unreachable(String),
    /// `401`: no token, or a token GitHub refuses.
    Unauthorized,
    /// `403` that is not a rate limit: the token cannot read this repository.
    Forbidden,
    NotFound,
    RateLimited,
    Other(String),
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReadError::Unreachable(why) => write!(f, "GitHub could not be reached: {why}"),
            ReadError::Unauthorized => write!(
                f,
                "GitHub refused the token (401): replace it with a valid one"
            ),
            ReadError::Forbidden => write!(
                f,
                "GitHub refused access (403): the token cannot read this repository"
            ),
            ReadError::NotFound => write!(
                f,
                "GitHub has no such repository, or the token cannot see it (404)"
            ),
            ReadError::RateLimited => write!(
                f,
                "GitHub's rate limit is reached: read the Source again later, or add a token"
            ),
            ReadError::Other(why) => write!(f, "{why}"),
        }
    }
}

/// One asset of a Release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    /// The API's address of the asset (needs the token of a private repository).
    pub api_url: String,
    /// The public download address.
    pub download_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub published_at: Option<String>,
    pub assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct ReleaseJson {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<AssetJson>,
}

#[derive(Deserialize)]
struct AssetJson {
    name: String,
    #[serde(default)]
    size: u64,
    url: String,
    browser_download_url: String,
}

/// How many Releases of a repository a read looks at, newest first.
const RELEASES_READ: usize = 30;
const LARGEST_ASSET: u64 = 1 << 30;

#[derive(Clone)]
pub struct GithubClient {
    base: String,
    http: reqwest::Client,
}

impl GithubClient {
    pub fn new(base: impl Into<String>) -> Self {
        let http = reqwest::Client::builder()
            .user_agent("pdo-extension-marketplace")
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(120))
            .build()
            .unwrap_or_default();
        Self {
            base: base.into().trim_end_matches('/').to_string(),
            http,
        }
    }

    pub fn from_env() -> Self {
        Self::new(std::env::var(API_ENV).unwrap_or_else(|_| DEFAULT_API.to_string()))
    }

    fn get(&self, url: &str, token: Option<&Token>) -> reqwest::RequestBuilder {
        let request = self.http.get(url);
        match token {
            Some(token) => request.bearer_auth(token.reveal()),
            None => request,
        }
    }

    /// The published Releases of `repo`, newest first (drafts and
    /// pre-releases left out).
    pub async fn releases(
        &self,
        repo: &str,
        token: Option<&Token>,
    ) -> Result<Vec<Release>, ReadError> {
        let url = format!(
            "{}/repos/{repo}/releases?per_page={RELEASES_READ}",
            self.base
        );
        let response = self
            .get(&url, token)
            .header("accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(unreachable)?;
        let response = judge(response)?;
        let list: Vec<ReleaseJson> = response.json().await.map_err(|e| {
            ReadError::Other(format!("GitHub's answer is not a list of Releases: {e}"))
        })?;
        Ok(list
            .into_iter()
            .filter(|r| !r.draft && !r.prerelease)
            .map(|r| Release {
                tag: r.tag_name,
                published_at: r.published_at,
                assets: r
                    .assets
                    .into_iter()
                    .map(|a| Asset {
                        name: a.name,
                        size: a.size,
                        api_url: a.url,
                        download_url: a.browser_download_url,
                    })
                    .collect(),
            })
            .collect())
    }

    /// The bytes of `asset`. A public Source downloads from the public
    /// address (no API quota); a private one from the API, with the token.
    pub async fn download(
        &self,
        asset: &Asset,
        token: Option<&Token>,
    ) -> Result<Vec<u8>, ReadError> {
        if asset.size > LARGEST_ASSET {
            return Err(ReadError::Other(format!(
                "`{}` announces {} bytes: too large to install",
                asset.name, asset.size
            )));
        }
        let request = match token {
            Some(token) => self
                .http
                .get(&asset.api_url)
                .bearer_auth(token.reveal())
                .header("accept", "application/octet-stream"),
            None => self.http.get(&asset.download_url),
        };
        let response = judge(request.send().await.map_err(unreachable)?)?;
        let bytes = response.bytes().await.map_err(unreachable)?;
        Ok(bytes.to_vec())
    }

    /// A file of the repository at `tag` (`path`), as text; `None` when the
    /// repository has no such file.
    pub async fn file(
        &self,
        repo: &str,
        path: &str,
        tag: &str,
        token: Option<&Token>,
    ) -> Result<Option<String>, ReadError> {
        let url = format!("{}/repos/{repo}/contents/{path}?ref={tag}", self.base);
        self.text(&url, token).await
    }

    /// The repository's own README at `tag`.
    pub async fn repository_readme(
        &self,
        repo: &str,
        tag: &str,
        token: Option<&Token>,
    ) -> Result<Option<String>, ReadError> {
        let url = format!("{}/repos/{repo}/readme?ref={tag}", self.base);
        self.text(&url, token).await
    }

    async fn text(&self, url: &str, token: Option<&Token>) -> Result<Option<String>, ReadError> {
        let response = self
            .get(url, token)
            .header("accept", "application/vnd.github.raw+json")
            .send()
            .await
            .map_err(unreachable)?;
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let response = judge(response)?;
        response.text().await.map(Some).map_err(unreachable)
    }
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
        other => ReadError::Other(format!("GitHub answered {other}")),
    })
}
