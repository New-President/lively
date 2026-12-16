//! `SearchQuery.cs` and `SearchQueryBuilder.cs`.

use std::fmt::Write as _;

use crate::{GalleryError, SortingType};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    tags: Vec<String>,
    name: Option<String>,
    page: u32,
    limit: u32,
    sorting: SortingType,
}

impl SearchQuery {
    pub fn tags(&self) -> &[String] {
        &self.tags
    }

    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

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
    ///
    /// Upstream pastes the name and tags in unescaped, so an `&` or `#` in a
    /// search cut it short; they are percent-encoded here.
    pub fn to_path(&self) -> String {
        let mut path = format!(
            "gallery/search?sortBy={}&page={}&perPage={}",
            self.sorting.as_str(),
            self.page,
            self.limit
        );
        if let Some(name) = &self.name {
            path.push_str("&query=");
            path.push_str(&encode(name));
        }
        if !self.tags.is_empty() {
            let tags: Vec<String> = self.tags.iter().map(|t| encode(t)).collect();
            path.push_str("&tags=");
            path.push_str(&tags.join(","));
        }
        path
    }
}

/// Defaults: trending, page 0, 25 per page, no name, no tags.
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
            tags: Vec::new(),
            name: None,
            page: 0,
            limit: 25,
            sorting: SortingType::Trending,
        })
    }

    pub fn sort_by(mut self, sorting: SortingType) -> Self {
        self.0.sorting = sorting;
        self
    }

    /// Adds to the tags already set.
    pub fn with_tags<I, S>(mut self, tags: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.0.tags.extend(tags.into_iter().map(Into::into));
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

    /// Search by name.
    pub fn with_search_query(mut self, name: impl Into<String>) -> Self {
        self.0.name = Some(name.into());
        self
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
            .with_search_query("rain & snow #1")
            .with_tags(["a b", "c,d"])
            .with_tags(["é"])
            .build();
        assert_eq!(
            query.to_path(),
            "gallery/search?sortBy=AllTimeTop&page=3&perPage=10&query=rain%20%26%20snow%20%231&tags=a%20b,c%2Cd,%C3%A9"
        );
    }

    #[test]
    fn zero_limit_is_refused() {
        assert!(SearchQueryBuilder::new().limit(0).is_err());
    }
}
