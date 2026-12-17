//! `GalleryClient.cs`.

use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use reqwest::{Method, StatusCode, header};
use serde::de::{DeserializeOwned, IgnoredAny};
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;

use crate::login::{self, AuthProvider};
use crate::models::from_json;
use crate::search::encode;
use crate::{
    ApiResponse, GalleryConfig, GalleryError, HealthResult, Page, ProfileDto, SearchQuery,
    TokenStore, TokensModel, WallpaperDto, api_errors,
};

/// The events `GalleryClient` raises.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GalleryEvent {
    LoggedIn,
    LoggedOut,
    WallpaperSubscribed(String),
    WallpaperUnsubscribed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadProgress {
    /// 0 to 100; stays 0 while the size is unknown.
    pub percent: u8,
    pub downloaded: u64,
    /// `None` when the server does not say.
    pub total: Option<u64>,
}

enum Body {
    Empty,
    Json(Vec<u8>),
    /// The `zip` part of the upload form; reopened for every attempt.
    Zip(PathBuf),
}

struct Call {
    method: Method,
    /// Relative to the API root, already encoded.
    path: String,
    body: Body,
}

impl Call {
    fn new(method: Method, path: impl Into<String>) -> Self {
        Self {
            method,
            path: path.into(),
            body: Body::Empty,
        }
    }
}

/// The last failed refresh, shared with the requests that waited for it.
struct Failure {
    epoch: u64,
    stale_token: String,
    error: GalleryError,
}

struct Inner {
    http: reqwest::Client,
    config: GalleryConfig,
    /// API root with a trailing slash.
    host: String,
    tokens: Arc<dyn TokenStore>,
    /// Held while comparing and replacing tokens.
    tokens_guard: Mutex<()>,
    refresh: tokio::sync::Mutex<Option<Failure>>,
    /// Counts finished refresh attempts.
    refresh_epoch: AtomicU64,
    current_user: RwLock<Option<ProfileDto>>,
    events: broadcast::Sender<GalleryEvent>,
    login: Mutex<Option<CancellationToken>>,
}

/// Cheap to clone; clones share the session.
///
/// Calls need a Tokio runtime with I/O and time enabled.
#[derive(Clone)]
pub struct GalleryClient {
    inner: Arc<Inner>,
}

impl GalleryClient {
    pub fn new(config: GalleryConfig, tokens: Arc<dyn TokenStore>) -> Result<Self, GalleryError> {
        let mut host = config.base_url.clone();
        if !host.ends_with('/') {
            host.push('/');
        }
        let url = reqwest::Url::parse(&host)
            .map_err(|e| GalleryError::Config(format!("base address: {e}")))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(GalleryError::Config(
                "base address must be http or https".into(),
            ));
        }
        Ok(Self {
            inner: Arc::new(Inner {
                http: reqwest::Client::builder().build()?,
                config,
                host,
                tokens,
                tokens_guard: Mutex::new(()),
                refresh: tokio::sync::Mutex::new(None),
                refresh_epoch: AtomicU64::new(0),
                current_user: RwLock::new(None),
                events: broadcast::Sender::new(64),
                login: Mutex::new(None),
            }),
        })
    }

    pub fn config(&self) -> &GalleryConfig {
        &self.inner.config
    }

    pub fn subscribe_events(&self) -> broadcast::Receiver<GalleryEvent> {
        self.inner.events.subscribe()
    }

    pub fn current_user(&self) -> Option<ProfileDto> {
        self.inner
            .current_user
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn tokens(&self) -> Option<TokensModel> {
        self.inner.tokens.get()
    }

    /// Signed in, with an access token that has not expired.
    pub fn is_logged_in(&self) -> bool {
        self.current_user().is_some()
            && self
                .tokens()
                .and_then(|t| t.expires_at())
                .is_some_and(|expiry| expiry > chrono::Utc::now())
    }

    /// Restores the session from the stored tokens.
    pub async fn initialize(&self) -> Result<(), GalleryError> {
        let user = self.get_me().await?;
        self.set_user(user);
        Ok(())
    }

    /// `MainViewModel.GalleryInit`: restore the stored session at start-up and
    /// skip quietly when there is none or it has expired. Returns whether the
    /// user is signed in now. Makes no request without a stored token.
    pub async fn restore_session(&self) -> bool {
        match self.initialize().await {
            Ok(()) => self.is_logged_in(),
            Err(error) if error.is_unauthorized() => {
                tracing::info!("Skipping login: {error}");
                false
            }
            Err(error) => {
                tracing::error!("Failed to login: {error}");
                false
            }
        }
    }

    /// Whether the share dialog may upload: only in debug builds, and only
    /// signed in (`ShareWallpaperViewModel`).
    pub fn can_upload(&self) -> bool {
        self.inner.config.login_enabled && self.is_logged_in()
    }

    /// Uploads the exported package `zip` and deletes that file afterwards,
    /// whether or not the upload worked.
    pub async fn upload_and_remove(&self, zip: &Path) -> Result<WallpaperDto, GalleryError> {
        let result = self.upload_wallpaper(zip).await;
        let _ = std::fs::remove_file(zip);
        result
    }

    /// The end of `LibraryViewModel.WallpaperDelete`: a wallpaper deleted from the
    /// library is also unsubscribed, unless `unsubscribe` is false (deleting
    /// from the subscriptions page) or the user is not signed in. An error is
    /// logged and does not stop the deletion. Returns whether the unsubscribe
    /// request succeeded.
    pub async fn unsubscribe_deleted(&self, id: &str, unsubscribe: bool) -> bool {
        if !unsubscribe || id.is_empty() || !self.is_logged_in() {
            return false;
        }
        match self.unsubscribe_from_wallpaper(id).await {
            Ok(_) => true,
            Err(error) => {
                tracing::error!("Failed to unsubscribe wallpaper: {error}");
                false
            }
        }
    }

    fn set_user(&self, user: Option<ProfileDto>) {
        let signed_in = user.is_some();
        *self
            .inner
            .current_user
            .write()
            .unwrap_or_else(PoisonError::into_inner) = user;
        if signed_in {
            self.emit(GalleryEvent::LoggedIn);
        }
    }

    fn emit(&self, event: GalleryEvent) {
        // Sending fails only when nobody listens.
        let _ = self.inner.events.send(event);
    }

    // Users

    pub async fn get_me(&self) -> Result<Option<ProfileDto>, GalleryError> {
        let call = Call::new(Method::GET, "users/@me");
        Ok(self.call::<ProfileDto>(&call, true).await?.data)
    }

    /// Deletes the account and forgets its tokens.
    pub async fn delete_account(&self) -> Result<(), GalleryError> {
        let call = Call::new(Method::DELETE, "users/@me");
        self.call::<IgnoredAny>(&call, true).await?;
        self.sign_out();
        Ok(())
    }

    // Authentication

    /// Opens the provider's page with `open_browser` and waits for the browser
    /// to come back with the authorisation code.
    ///
    /// A new call ends one that is still waiting.
    pub async fn request_code(
        &self,
        provider: AuthProvider,
        open_browser: impl FnOnce(&str),
        cancel: &CancellationToken,
    ) -> Result<String, GalleryError> {
        let replaced = cancel.child_token();
        if let Some(previous) = self
            .inner
            .login
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(replaced.clone())
        {
            previous.cancel();
        }
        let config = &self.inner.config;
        let wait = async {
            let listener = login::bind(config.callback_port).await?;
            open_browser(match provider {
                AuthProvider::Google => &config.google_auth_url,
                AuthProvider::Github => &config.github_auth_url,
            });
            login::wait_for_code(listener, provider).await
        };
        tokio::select! {
            () = replaced.cancelled() => Err(GalleryError::Cancelled),
            result = wait => result,
        }
    }

    /// Trades an authorisation code for tokens and signs in.
    pub async fn authenticate(
        &self,
        provider: AuthProvider,
        code: &str,
    ) -> Result<TokensModel, GalleryError> {
        // Upstream uses the `google-token` route for GitHub as well.
        let call = Call::new(
            Method::POST,
            format!(
                "auth/google-token?code={}&provider={}",
                encode(code),
                provider.as_str()
            ),
        );
        let response = self.call::<TokensModel>(&call, false).await?;
        let mut tokens = require(response)?;
        tokens.provider = Some(provider.as_str().into());
        {
            let _guard = self.lock_tokens();
            self.store(tokens.clone());
        }
        let user = self.get_me().await?;
        self.set_user(user);
        Ok(tokens)
    }

    /// Ends the session on the server and forgets the tokens.
    ///
    /// When the server no longer accepts the tokens the session is dropped
    /// locally and the error is still returned.
    pub async fn logout(&self) -> Result<bool, GalleryError> {
        let call = Call::new(Method::GET, "auth/logout");
        match self.call::<IgnoredAny>(&call, true).await {
            Ok(response) => {
                self.sign_out();
                Ok(response.success)
            }
            Err(error) => {
                if error.is_unauthorized() {
                    self.sign_out();
                }
                Err(error)
            }
        }
    }

    fn sign_out(&self) {
        {
            let _guard = self.lock_tokens();
            if let Err(error) = self.inner.tokens.clear() {
                tracing::warn!("cannot clear stored tokens: {error}");
            }
        }
        self.set_user(None);
        self.emit(GalleryEvent::LoggedOut);
    }

    fn lock_tokens(&self) -> std::sync::MutexGuard<'_, ()> {
        self.inner
            .tokens_guard
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn store(&self, tokens: TokensModel) {
        if let Err(error) = self.inner.tokens.set(tokens) {
            tracing::warn!("cannot save tokens: {error}");
        }
    }

    // Gallery

    /// Downloads a wallpaper archive to `destination`.
    ///
    /// The data goes to a `.part` file that is renamed when complete, so an
    /// error or cancellation leaves nothing behind.
    pub async fn download_wallpaper(
        &self,
        id: &str,
        destination: &Path,
        cancel: &CancellationToken,
        mut progress: impl FnMut(DownloadProgress),
    ) -> Result<(), GalleryError> {
        let call = Call::new(Method::GET, format!("gallery/{}/download", encode(id)));
        let download = async {
            let mut response = tokio::time::timeout(
                self.inner.config.request_timeout(),
                self.send(&call, true, false),
            )
            .await
            .map_err(|_| GalleryError::Timeout)??;
            let status = response.status();
            if status == StatusCode::UNAUTHORIZED {
                return Err(GalleryError::TokensExpired);
            }
            if !status.is_success() {
                let body = response.bytes().await?;
                return Err(
                    match from_json::<ApiResponse<IgnoredAny>>(&body).map(|r| r.errors) {
                        Ok(Some(errors)) if !errors.is_empty() => GalleryError::Api(errors),
                        _ => GalleryError::Status(status.as_u16()),
                    },
                );
            }

            let total = response.content_length();
            let mut part = PartFile::create(destination)?;
            let mut state = DownloadProgress {
                percent: 0,
                downloaded: 0,
                total,
            };
            // Shows that the download has started before the first data.
            progress(state);
            while let Some(chunk) = response.chunk().await? {
                part.write(&chunk)?;
                state.downloaded += chunk.len() as u64;
                let percent = percent(state.downloaded, total);
                if total.is_none() || percent != state.percent {
                    state.percent = percent;
                    progress(state);
                }
            }
            part.finish(destination)?;
            if state.percent != 100 {
                state.percent = 100;
                state.total = Some(state.downloaded);
                progress(state);
            }
            Ok(())
        };
        tokio::select! {
            biased;
            () = cancel.cancelled() => Err(GalleryError::Cancelled),
            result = download => result,
        }
    }

    /// Uploads a wallpaper `.zip` package.
    pub async fn upload_wallpaper(&self, zip: &Path) -> Result<WallpaperDto, GalleryError> {
        let call = Call {
            method: Method::POST,
            path: "gallery".into(),
            body: Body::Zip(zip.into()),
        };
        require(self.call(&call, true).await?)
    }

    pub async fn get_wallpaper_info(&self, id: &str) -> Result<WallpaperDto, GalleryError> {
        let call = Call::new(Method::GET, format!("gallery/{}", encode(id)));
        let mut dto = require(self.call(&call, true).await?)?;
        self.fill_links(&mut dto);
        Ok(dto)
    }

    pub async fn search_wallpapers(
        &self,
        query: &SearchQuery,
    ) -> Result<Page<WallpaperDto>, GalleryError> {
        let call = Call::new(Method::GET, query.to_path());
        let mut page: Page<WallpaperDto> = require(self.call(&call, true).await?)?;
        page.data.iter_mut().for_each(|dto| self.fill_links(dto));
        Ok(page)
    }

    fn fill_links(&self, dto: &mut WallpaperDto) {
        let base = format!("{}gallery/{}", self.inner.host, encode(&dto.id));
        dto.preview = dto.is_preview_available.then(|| format!("{base}/preview"));
        dto.thumbnail = Some(format!("{base}/thumbnail"));
    }

    // Subscriptions

    pub async fn get_wallpaper_subscriptions(&self) -> Result<Vec<WallpaperDto>, GalleryError> {
        let call = Call::new(Method::GET, "users/@me/wallpapers");
        let mut list: Vec<WallpaperDto> = require(self.call(&call, true).await?)?;
        list.iter_mut().for_each(|dto| self.fill_links(dto));
        Ok(list)
    }

    /// Returns the server's `success` flag.
    ///
    /// "Already subscribed" is an error, but still raises the event.
    pub async fn subscribe_to_wallpaper(&self, id: &str) -> Result<bool, GalleryError> {
        let call = Call::new(Method::PUT, format!("users/@me/wallpapers/{}", encode(id)));
        let result = self.call::<IgnoredAny>(&call, true).await;
        let subscribed = match &result {
            Ok(_) => true,
            Err(e) => e.has_api_error(api_errors::ALREADY_SUBSCRIBED_TO_WALLPAPER),
        };
        if subscribed {
            self.emit(GalleryEvent::WallpaperSubscribed(id.into()));
        }
        Ok(result?.success)
    }

    pub async fn unsubscribe_from_wallpaper(&self, id: &str) -> Result<bool, GalleryError> {
        let call = Call::new(
            Method::DELETE,
            format!("users/@me/wallpapers/{}", encode(id)),
        );
        let response = self.call::<IgnoredAny>(&call, true).await?;
        self.emit(GalleryEvent::WallpaperUnsubscribed(id.into()));
        Ok(response.success)
    }

    // Other

    /// `None` when the server answers with an unsuccessful status.
    pub async fn backend_health(&self) -> Result<Option<HealthResult>, GalleryError> {
        let response = self
            .execute(&Call::new(Method::GET, "health"), None, true)
            .await?;
        let status = response.status();
        if !status.is_success() {
            return Ok(None);
        }
        let body = response.bytes().await?;
        from_json(&body)
            .map(Some)
            .map_err(|e| GalleryError::Decode {
                status: status.as_u16(),
                message: e.to_string(),
            })
    }

    // Internals

    /// One API call with the answer envelope checked.
    async fn call<T: DeserializeOwned>(
        &self,
        call: &Call,
        auth: bool,
    ) -> Result<ApiResponse<T>, GalleryError> {
        let response = self.send(call, auth, true).await?;
        self.read(response).await
    }

    async fn read<T: DeserializeOwned>(
        &self,
        response: reqwest::Response,
    ) -> Result<ApiResponse<T>, GalleryError> {
        let status = response.status();
        if status == StatusCode::UNAUTHORIZED {
            return Err(GalleryError::TokensExpired);
        }
        let body = response.bytes().await?;
        let parsed = if body.iter().all(u8::is_ascii_whitespace) {
            Ok(ApiResponse {
                success: false,
                data: None,
                errors: None,
                status_code: 0,
            })
        } else {
            // The envelope first: error answers need not carry data of type T.
            match from_json::<ApiResponse<IgnoredAny>>(&body) {
                Ok(envelope) => match envelope.errors {
                    Some(errors) if !errors.is_empty() || !envelope.success => {
                        return Err(GalleryError::Api(errors));
                    }
                    _ => from_json::<ApiResponse<T>>(&body),
                },
                Err(e) => Err(e),
            }
        };
        if !status.is_success() {
            return Err(GalleryError::Status(status.as_u16()));
        }
        let mut parsed = parsed.map_err(|e| GalleryError::Decode {
            status: status.as_u16(),
            message: e.to_string(),
        })?;
        parsed.status_code = status.as_u16();
        Ok(parsed)
    }

    /// Sends a call; on 401 refreshes the tokens once and sends it again.
    async fn send(
        &self,
        call: &Call,
        auth: bool,
        limit_time: bool,
    ) -> Result<reqwest::Response, GalleryError> {
        if !auth {
            return self.execute(call, None, limit_time).await;
        }
        // Read before the request, so a refresh that finishes while it is in
        // flight counts as newer.
        let epoch = self.inner.refresh_epoch.load(Ordering::SeqCst);
        let token = self.access_token()?;
        let response = self.execute(call, Some(&token), limit_time).await?;
        if response.status() != StatusCode::UNAUTHORIZED {
            return Ok(response);
        }

        // A task of its own: the server may rotate the refresh token, so the
        // answer must be stored even if our caller gives up.
        let client = self.clone();
        tokio::spawn(async move { client.refresh(token, epoch).await })
            .await
            .map_err(|e| GalleryError::Io(Arc::new(std::io::Error::other(e))))??;
        let token = self.access_token()?;
        self.execute(call, Some(&token), limit_time).await
    }

    fn access_token(&self) -> Result<String, GalleryError> {
        self.tokens()
            .and_then(|t| t.access_token)
            .ok_or(GalleryError::NotLoggedIn)
    }

    /// Replaces `stale_token`, once however many requests ask at the same time.
    async fn refresh(&self, stale_token: String, epoch: u64) -> Result<(), GalleryError> {
        let mut failure = self.inner.refresh.lock().await;
        let tokens = self.tokens().ok_or(GalleryError::NotLoggedIn)?;
        match &tokens.access_token {
            None => return Err(GalleryError::NotLoggedIn),
            Some(current) if *current != stale_token => return Ok(()),
            Some(_) => {}
        }
        if let Some(last) = failure.as_ref()
            && last.epoch > epoch
            && last.stale_token == stale_token
        {
            return Err(last.error.clone());
        }

        let result = self.request_refresh(&tokens).await;
        let finished = self.inner.refresh_epoch.fetch_add(1, Ordering::SeqCst) + 1;
        match result {
            Ok(mut new) => {
                new.provider = tokens.provider;
                let _guard = self.lock_tokens();
                // A sign-out or new sign-in meanwhile wins.
                if self.tokens().and_then(|t| t.access_token) == Some(stale_token) {
                    self.store(new);
                }
                *failure = None;
                Ok(())
            }
            Err(error) => {
                *failure = Some(Failure {
                    epoch: finished,
                    stale_token,
                    error: error.clone(),
                });
                Err(error)
            }
        }
    }

    async fn request_refresh(&self, tokens: &TokensModel) -> Result<TokensModel, GalleryError> {
        if tokens.refresh_token.is_none() {
            return Err(GalleryError::NotLoggedIn);
        }
        let body =
            serde_json::to_vec(tokens).map_err(|e| GalleryError::TokenStore(e.to_string()))?;
        let call = Call {
            method: Method::POST,
            path: "auth/refresh".into(),
            body: Body::Json(body),
        };
        let response = self.execute(&call, None, true).await?;
        let new: TokensModel = require(self.read(response).await?)?;
        if new.access_token.is_none() {
            return Err(GalleryError::MissingData(200));
        }
        Ok(new)
    }

    /// Builds and sends one HTTP request.
    async fn execute(
        &self,
        call: &Call,
        token: Option<&str>,
        limit_time: bool,
    ) -> Result<reqwest::Response, GalleryError> {
        let url = format!("{}{}", self.inner.host, call.path);
        let mut request = self.inner.http.request(call.method.clone(), url);
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if limit_time {
            request = request.timeout(self.inner.config.request_timeout());
        }
        match &call.body {
            Body::Empty => {}
            Body::Json(json) => {
                request = request
                    .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
                    .body(json.clone());
            }
            Body::Zip(path) => {
                let file = tokio::fs::File::open(path).await?;
                let length = file.metadata().await?.len();
                let part = reqwest::multipart::Part::stream_with_length(file, length)
                    .file_name("lively.zip")
                    .mime_str("application/zip")?;
                request = request.multipart(reqwest::multipart::Form::new().part("zip", part));
            }
        }
        Ok(request.send().await?)
    }
}

fn require<T>(response: ApiResponse<T>) -> Result<T, GalleryError> {
    response
        .data
        .ok_or(GalleryError::MissingData(response.status_code))
}

fn percent(done: u64, total: Option<u64>) -> u8 {
    match total {
        Some(total) if total > 0 => (u128::from(done) * 100 / u128::from(total)).min(100) as u8,
        _ => 0,
    }
}

/// A download in progress; removed on drop unless it was finished.
struct PartFile {
    path: PathBuf,
    file: Option<File>,
}

impl PartFile {
    fn create(destination: &Path) -> std::io::Result<Self> {
        let mut path = destination.as_os_str().to_owned();
        path.push(".part");
        let path = PathBuf::from(path);
        let file = File::create(&path)?;
        Ok(Self {
            path,
            file: Some(file),
        })
    }

    fn write(&mut self, data: &[u8]) -> std::io::Result<()> {
        match &mut self.file {
            Some(file) => file.write_all(data),
            None => Err(std::io::Error::other("download file already closed")),
        }
    }

    fn finish(mut self, destination: &Path) -> std::io::Result<()> {
        // Closed before the rename.
        drop(self.file.take());
        std::fs::rename(&self.path, destination)
    }
}

impl Drop for PartFile {
    fn drop(&mut self) {
        drop(self.file.take());
        // Gone already after a successful rename.
        if let Err(error) = std::fs::remove_file(&self.path)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("cannot remove partial download: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::percent;

    #[test]
    fn percent_of_a_download() {
        assert_eq!(percent(0, Some(200)), 0);
        assert_eq!(percent(100, Some(200)), 50);
        assert_eq!(percent(200, Some(200)), 100);
        assert_eq!(percent(5, Some(0)), 0);
        assert_eq!(percent(5, None), 0);
    }
}
