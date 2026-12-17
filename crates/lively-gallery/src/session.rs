//! What the gallery pages derive from the client's answers: the paged
//! collection (`GalleryViewModel.GetPagedItemsAsync`), the restore dialog's
//! list (`GalleryLoginViewModel.RestoreSubscribedWallpapers`) and the
//! subscriptions page (`GallerySubscriptionViewModel`).

use std::time::Duration;

use crate::{GalleryClient, GalleryError, SearchQueryBuilder, SortingType, WallpaperDto};

/// Wallpapers per request of the collection page.
const PAGE_SIZE: u32 = 10;

/// A wallpaper of the collection and whether it is already in the library.
#[derive(Debug, Clone, PartialEq)]
pub struct GalleryItem {
    pub dto: WallpaperDto,
    pub installed: bool,
}

impl GalleryItem {
    /// `SetCacheImage`: the preview, else the thumbnail; fetch it through
    /// [`DiskCache::get_file`](crate::DiskCache::get_file).
    pub fn image_url(&self) -> Option<&str> {
        self.dto
            .preview
            .as_deref()
            .or(self.dto.thumbnail.as_deref())
    }
}

/// The collection: newest first, ten per request, loaded page by page as the
/// user scrolls. Like the toolkit's incremental list it goes on until a page
/// comes back empty.
#[derive(Debug, Default)]
pub struct GalleryPager {
    next_page: u32,
    loaded: usize,
    finished: bool,
}

impl GalleryPager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether another page may be requested; false after an empty page.
    pub fn has_more(&self) -> bool {
        !self.finished
    }

    /// How many wallpapers have been loaded: the count the page shows.
    pub fn count(&self) -> usize {
        self.loaded
    }

    /// Starts again from the first page, as after signing in.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Requests the next page. The page counter moves on even if the request
    /// fails, as upstream's does. `installed` says whether an id is in the library.
    pub async fn load_next(
        &mut self,
        client: &GalleryClient,
        installed: impl Fn(&str) -> bool,
    ) -> Result<Vec<GalleryItem>, GalleryError> {
        let query = SearchQueryBuilder::new()
            .sort_by(SortingType::Newest)
            .page(self.next_page)
            .limit(PAGE_SIZE)?
            .build();
        self.next_page += 1;
        let page = client.search_wallpapers(&query).await?;
        if page.data.is_empty() {
            self.finished = true;
        }
        self.loaded += page.data.len();
        Ok(page
            .data
            .into_iter()
            .map(|dto| GalleryItem {
                installed: installed(&dto.id),
                dto,
            })
            .collect())
    }
}

/// The pause between signing in and the restore dialog.
pub const RESTORE_DELAY: Duration = Duration::from_millis(3500);

/// The subscriptions that are not in the library. Every one of them is offered
/// selected; the dialog's select-all and select-none are the UI's.
pub async fn missing_subscriptions(
    client: &GalleryClient,
    installed: impl Fn(&str) -> bool,
) -> Result<Vec<WallpaperDto>, GalleryError> {
    let mut subscriptions = client.get_wallpaper_subscriptions().await?;
    subscriptions.retain(|dto| !installed(&dto.id));
    Ok(subscriptions)
}

/// After signing in: wait `delay` once (one timer, no polling), and when the
/// user is still signed in, list the missing subscriptions. An empty list
/// means there is nothing to ask. Call with [`RESTORE_DELAY`] and show the
/// dialog when the list is not empty; install the chosen ones with
/// [`Downloads::install`](crate::Downloads::install).
pub async fn restore_candidates(
    client: &GalleryClient,
    delay: Duration,
    installed: impl Fn(&str) -> bool,
) -> Result<Vec<WallpaperDto>, GalleryError> {
    tokio::time::sleep(delay).await;
    if !client.is_logged_in() {
        return Ok(Vec::new());
    }
    missing_subscriptions(client, installed).await
}

/// A row of the subscriptions page.
#[derive(Debug, Clone, PartialEq)]
pub struct SubscriptionItem {
    pub dto: WallpaperDto,
    /// In the library and ready to set.
    pub installed: bool,
    pub downloading: bool,
}

/// Not-installed items first; otherwise the server's order stays.
pub fn sort_not_installed_first(items: &mut [SubscriptionItem]) {
    items.sort_by_key(|item| item.installed);
}

impl GalleryClient {
    /// `PopulateSubbedWallpapers` with the sorting of the page. `state` gives,
    /// for an id in the library, `(ready to set, downloading)`.
    pub async fn subscription_items(
        &self,
        state: impl Fn(&str) -> Option<(bool, bool)>,
    ) -> Result<Vec<SubscriptionItem>, GalleryError> {
        let mut items: Vec<SubscriptionItem> = self
            .get_wallpaper_subscriptions()
            .await?
            .into_iter()
            .map(|dto| {
                let (installed, downloading) = state(&dto.id).unwrap_or((false, false));
                SubscriptionItem {
                    dto,
                    installed,
                    downloading,
                }
            })
            .collect();
        sort_not_installed_first(&mut items);
        Ok(items)
    }
}
