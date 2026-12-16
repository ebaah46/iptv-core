use crate::store::Store;
use anyhow::{Context, Result as Res};
use core::ports::CacheStore;
use std::fmt::Debug;
use std::sync::Arc;

/**
 * This is the concrete cache implementation that supports file based caching
 * for the IPTV library. This cache implementation provides a persistent
 * file store relying on the underlying store to provide the basic caching
 * functionality needed.
 */

#[derive(Debug)]
pub struct IptvCacheStore<S: Store> {
    store: Arc<S>,
}

impl<S: Store> IptvCacheStore<S> {
    pub fn new(store: Arc<S>) -> Self {
        Self { store }
    }
}

impl<S: Store> CacheStore for IptvCacheStore<S> {
    fn save_channels(&self, channels: &core::domain::channel::Channels) -> Res<()> {
        self.store.save_item("iptv:channels", channels)
    }

    fn load_channels(&self) -> Res<core::domain::channel::Channels> {
        self.store
            .get_item("iptv:channels")
            .with_context(|| "No known channels for given key:iptv:channels")
    }

    fn save_feeds(&self, feeds: &core::domain::feed::Feeds) -> Res<()> {
        self.store.save_item("iptv:feeds", feeds)
    }

    fn load_feeds(&self) -> Res<core::domain::feed::Feeds> {
        self.store
            .get_item("iptv:feeds")
            .with_context(|| "No known feeds for given key:iptv:feeds")
    }

    fn save_streams(&self, streams: &core::domain::stream::Streams) -> Res<()> {
        self.store.save_item("iptv:streams", streams)
    }

    fn load_streams(&self) -> Res<core::domain::stream::Streams> {
        self.store
            .get_item("iptv:streams")
            .with_context(|| "No know streams for given key:iptv:streams")
    }

    fn save_categories(&self, categories: &core::domain::category::Categories) -> Res<()> {
        self.store.save_item("iptv:categories", categories)
    }

    fn load_categories(&self) -> Res<core::domain::category::Categories> {
        self.store
            .get_item("iptv:categories")
            .with_context(|| "No known categories for given key: iptv:categories")
    }

    fn save_countries(&self, countries: &core::domain::country::Countries) -> Res<()> {
        self.store.save_item("iptv:countries", countries)
    }

    fn load_countries(&self) -> Res<core::domain::country::Countries> {
        self.store
            .get_item("iptv:countries")
            .with_context(|| "No known countries for key: iptv:countries")
    }

    fn save_languages(&self, languages: &core::domain::language::Languages) -> Res<()> {
        self.store.save_item("iptv:languages", languages)
    }

    fn load_languages(&self) -> Res<core::domain::language::Languages> {
        self.store
            .get_item("iptv:languages")
            .with_context(|| "No known languages for given key:iptv:languages")
    }

    fn save_guides(&self, guides: &core::domain::guide::Guides) -> Res<()> {
        self.store.save_item("iptv:guides", guides)
    }

    fn load_guides(&self) -> Res<core::domain::guide::Guides> {
        self.store
            .get_item("iptv:guides")
            .with_context(|| "No known guides for given key: iptv:guides")
    }

    fn save_programs(&self, programs: &core::domain::program::Programs) -> Res<()> {
        self.store.save_item("iptv:programs", programs)
    }

    fn load_programs(&self) -> Res<core::domain::program::Programs> {
        self.store
            .get_item("iptv:programs")
            .with_context(|| "No known programs for key: iptv:programs")
    }

    fn save_logos(&self, logos: &core::domain::logo::Logos) -> Res<()> {
        self.store.save_item("iptv:logos", logos)
    }

    fn load_logos(&self) -> Res<core::domain::logo::Logos> {
        self.store
            .get_item("iptv:logos")
            .with_context(|| "No known logos for key: iptv:logos")
    }
}
