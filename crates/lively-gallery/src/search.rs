//! `SearchQuery.cs` and `SearchQueryBuilder.cs`.

use std::fmt::Write as _;

use crate::{GalleryError, SortingType};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    page: u32,
    limit: u32,
    sorting: SortingType,
}

impl SearchQuery {
    pub fn page(&self) -> u32 {
        self.page
    }

    pub fn limit(&self) -> u32 {
        self.limit
    }

    pub fn sorting(&self) -> SortingType {
        self.sorting
    }

    /// The request path relative to the API root.
    pub fn to_path(&self) -> String {
        format!(
            "gallery/search?sortBy={}&page={}&perPage={}",
            self.sorting.as_str(),
            self.page,
            self.limit
        )
    }
}

/// Defaults: trending, page 0, 25 per page.
#[derive(Debug, Clone)]
pub struct SearchQueryBuilder(SearchQuery);

impl Default for SearchQueryBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchQueryBuilder {
    pub fn new() -> Self {
        Self(SearchQuery {
            page: 0,
            limit: 25,
            sorting: SortingType::Trending,
        })
    }

    pub fn sort_by(mut self, sorting: SortingType) -> Self {
        self.0.sorting = sorting;
        self
    }

    pub fn page(mut self, page: u32) -> Self {
        self.0.page = page;
        self
    }

    pub fn limit(mut self, limit: u32) -> Result<Self, GalleryError> {
        if limit == 0 {
            return Err(GalleryError::Config("limit should be more than 0".into()));
        }
        self.0.limit = limit;
        Ok(self)
    }

    pub fn build(self) -> SearchQuery {
        self.0
    }
}

/// Percent-encodes everything but RFC 3986 unreserved characters.
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            // Writing to a String cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_upstream() {
        assert_eq!(
            SearchQueryBuilder::new().build().to_path(),
            "gallery/search?sortBy=Trending&page=0&perPage=25"
        );
    }

    #[test]
    fn all_parts_in_upstream_order() {
        let query = SearchQueryBuilder::new()
            .sort_by(SortingType::AllTimeTop)
            .page(3)
            .limit(10)
            .unwrap()
            .build();
        assert_eq!(
            query.to_path(),
            "gallery/search?sortBy=AllTimeTop&page=3&perPage=10"
        );
    }

    #[test]
    fn zero_limit_is_refused() {
        assert!(SearchQueryBuilder::new().limit(0).is_err());
    }
}
