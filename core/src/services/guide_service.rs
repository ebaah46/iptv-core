use crate::domain::{Guides, Programs};
use crate::ports::ProgramDataSource;
use crate::services::CatalogRepository;
use anyhow::{Result as Res, bail};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::Arc;

/**
 * Retrieves the program outline (EPG schedule) for individual channels.
 *
 * Guide metadata (`guides.json`) is part of the catalog snapshot and is
 * supplied by the repository. The actual schedules live in external XMLTV
 * documents referenced by that metadata; this service resolves the source for
 * a requested channel, fetches and parses it on demand, and caches the parsed
 * programs per source URL.
 */

pub trait GuideService: Debug + Send + Sync {
    /// Returns the full guide metadata (channel -> XMLTV source mappings).
    fn get_guides(&self) -> Guides;

    /// Returns the guide metadata entries bound to the given channel id.
    fn get_guides_by_channel(&self, channel_id: &str) -> Guides;

    /// Returns the program outline for the given channel id.
    ///
    /// The returned `Program`s carry the guide-internal channel id (typically
    /// `{channel_id}@{feed_id}`) in `channel_id`.
    fn get_programs(&self, channel_id: &str) -> Res<Programs>;

    /// Drops all cached parsed program sources, so the next lookup re-fetches
    /// them from the program data source. Guide metadata is refreshed through
    /// the catalog repository.
    fn clear_cache(&self);
}

pub struct IptvGuideService {
    repository: Arc<dyn CatalogRepository>,
    program_source: Arc<dyn ProgramDataSource>,
    /// Parsed programs per XMLTV source URL. A single source is shared by many
    /// channels, so caching it avoids re-downloading the same document.
    programs_by_source: RwLock<HashMap<String, Programs>>,
}

impl Debug for IptvGuideService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IptvGuideService").finish_non_exhaustive()
    }
}

impl IptvGuideService {
    pub fn new(
        repository: Arc<dyn CatalogRepository>,
        program_source: Arc<dyn ProgramDataSource>,
    ) -> Self {
        Self {
            repository,
            program_source,
            programs_by_source: RwLock::new(HashMap::new()),
        }
    }

    /// Returns the parsed programs for an XMLTV source, fetching and caching it
    /// on first use. Only successful fetches are cached.
    fn programs_for_source(&self, source_url: &str) -> Res<Programs> {
        if let Some(cached) = self.programs_by_source.read().get(source_url) {
            return Ok(cached.clone());
        }
        let programs = self.program_source.fetch_programs(source_url)?;
        self.programs_by_source
            .write()
            .insert(source_url.to_string(), programs.clone());
        Ok(programs)
    }
}

impl GuideService for IptvGuideService {
    fn get_guides(&self) -> Guides {
        self.repository.get_guides()
    }

    fn get_guides_by_channel(&self, channel_id: &str) -> Guides {
        self.repository.get_guides_by_channel(channel_id)
    }

    fn get_programs(&self, channel_id: &str) -> Res<Programs> {
        let channel_id = channel_id.to_ascii_lowercase();
        let guides = self.repository.get_guides_by_channel(&channel_id);

        if guides.is_empty() {
            bail!("no guide found for channel '{channel_id}'");
        }

        let mut programs: Programs = Vec::new();
        for guide in guides {
            let Some(source) = pick_source(&guide) else {
                continue;
            };
            let xmltv_id = xmltv_channel_id(&guide);
            let fetched = self.programs_for_source(&source.url)?;
            programs.extend(
                fetched
                    .into_iter()
                    .filter(|p| p.channel_id.eq_ignore_ascii_case(&xmltv_id)),
            );
        }

        Ok(programs)
    }

    fn clear_cache(&self) {
        self.programs_by_source.write().clear();
    }
}

/// The guide's internal XMLTV channel id: `{channel_id}@{feed_id}`, or just
/// `{channel_id}` when no feed is bound.
fn xmltv_channel_id(guide: &crate::domain::Guide) -> String {
    match (&guide.channel, &guide.feed) {
        (Some(channel), Some(feed)) => format!("{channel}@{feed}"),
        (Some(channel), None) => channel.clone(),
        (None, _) => String::new(),
    }
}

/// Prefer a plain XML source; fall back to the first available source of any
/// format. Returns `None` when the guide has no sources.
fn pick_source(guide: &crate::domain::Guide) -> Option<&crate::domain::GuideSource> {
    guide
        .sources
        .iter()
        .find(|s| s.format.eq_ignore_ascii_case("XML"))
        .or_else(|| guide.sources.first())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Guide, GuideSource, Program};
    use crate::services::test_support::MockCatalogRepository;
    use anyhow::Result as Res;
    use chrono::Utc;
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// Test double backing `ProgramDataSource`, holding per source URL the
    /// programs returned for it.
    #[derive(Debug, Default)]
    struct MockProgramDataSource {
        programs_by_url: HashMap<String, Programs>,
        program_fetches: AtomicUsize,
        fail_programs: AtomicBool,
    }

    impl MockProgramDataSource {
        fn program_fetches(&self) -> usize {
            self.program_fetches.load(Ordering::SeqCst)
        }
    }

    impl ProgramDataSource for MockProgramDataSource {
        fn fetch_programs(&self, source_url: &str) -> Res<Programs> {
            self.program_fetches.fetch_add(1, Ordering::SeqCst);
            if self.fail_programs.load(Ordering::SeqCst) {
                anyhow::bail!("source fetch failed");
            }
            Ok(self
                .programs_by_url
                .get(source_url)
                .cloned()
                .unwrap_or_default())
        }
    }

    fn program(channel: &str, title: &str) -> Arc<Program> {
        Arc::new(Program {
            channel_id: channel.to_string(),
            title: title.to_string(),
            description: String::new(),
            start: Utc::now(),
            stop: Utc::now(),
        })
    }

    fn guide(channel: &str, feed: Option<&str>, url: &str) -> Arc<Guide> {
        Arc::new(Guide {
            channel: Some(channel.to_string()),
            feed: feed.map(|f| f.to_string()),
            site: "example.com".to_string(),
            site_id: "site-side-id".to_string(),
            site_name: "Example".to_string(),
            lang: "en".to_string(),
            sources: vec![GuideSource {
                host: "example.com".to_string(),
                url: url.to_string(),
                format: "XML".to_string(),
            }],
        })
    }

    #[test]
    fn get_programs_resolves_and_filters_by_channel() {
        let url = "https://example.com/guide.xml";
        let xmltv_id = "24HourFreeMovies.us@SD";

        let repository = Arc::new(MockCatalogRepository::default().with_guides(vec![guide(
            "24HourFreeMovies.us",
            Some("SD"),
            url,
        )]));
        let source = Arc::new(MockProgramDataSource {
            programs_by_url: HashMap::from([(
                url.to_string(),
                vec![
                    program(xmltv_id, "Scott Jennings"),
                    program("OtherChannel.us@SD", "Unrelated"),
                ],
            )]),
            ..Default::default()
        });

        let service = IptvGuideService::new(repository, source);
        let programs = service
            .get_programs("24hourfreemovies.us")
            .expect("programs");

        assert_eq!(programs.len(), 1);
        assert_eq!(programs[0].title, "Scott Jennings");
    }

    #[test]
    fn get_programs_errors_for_unknown_channel() {
        let repository = Arc::new(MockCatalogRepository::default());
        let source = Arc::new(MockProgramDataSource::default());
        let service = IptvGuideService::new(repository, source);
        assert!(service.get_programs("missing.channel").is_err());
    }

    #[test]
    fn get_guides_returns_repository_guides() {
        let repository = Arc::new(MockCatalogRepository::default().with_guides(vec![guide(
            "BBCOne.uk",
            None,
            "https://example.com/bbc.xml",
        )]));
        let source = Arc::new(MockProgramDataSource::default());
        let service = IptvGuideService::new(repository, source.clone());

        assert_eq!(service.get_guides().len(), 1);
        assert_eq!(service.get_guides().len(), 1);
        assert_eq!(source.program_fetches(), 0);
    }

    #[test]
    fn get_guides_by_channel_returns_only_matching_guides() {
        let repository = Arc::new(MockCatalogRepository::default().with_guides(vec![
            guide("BBCOne.uk", None, "https://example.com/bbc.xml"),
            guide("BBCNews.uk", Some("SD"), "https://example.com/news.xml"),
        ]));
        let source = Arc::new(MockProgramDataSource::default());
        let service = IptvGuideService::new(repository, source);

        let guides = service.get_guides_by_channel("bbcnews.uk");
        assert_eq!(guides.len(), 1);
        assert_eq!(guides[0].channel.as_deref(), Some("BBCNews.uk"));
        assert!(
            service
                .get_guides_by_channel("missing.channel")
                .is_empty()
        );
    }

    #[test]
    fn program_source_is_fetched_once_and_shared_across_channels() {
        let url = "https://example.com/us/guide.xml";
        let repository = Arc::new(MockCatalogRepository::default().with_guides(vec![
            guide("ChannelA.us", Some("SD"), url),
            guide("ChannelB.us", Some("SD"), url),
        ]));
        let source = Arc::new(MockProgramDataSource {
            programs_by_url: HashMap::from([(
                url.to_string(),
                vec![
                    program("ChannelA.us@SD", "A Show"),
                    program("ChannelB.us@SD", "B Show"),
                ],
            )]),
            ..Default::default()
        });

        let service = IptvGuideService::new(repository, source.clone());
        assert_eq!(
            service.get_programs("channela.us").unwrap()[0].title,
            "A Show"
        );
        assert_eq!(
            service.get_programs("channelb.us").unwrap()[0].title,
            "B Show"
        );
        assert_eq!(source.program_fetches(), 1);
    }

    #[test]
    fn different_sources_are_cached_separately() {
        let url_a = "https://example.com/a.xml";
        let url_b = "https://example.com/b.xml";
        let repository = Arc::new(MockCatalogRepository::default().with_guides(vec![
            guide("ChannelA.us", Some("SD"), url_a),
            guide("ChannelB.us", Some("SD"), url_b),
        ]));
        let source = Arc::new(MockProgramDataSource {
            programs_by_url: HashMap::from([
                (url_a.to_string(), vec![program("ChannelA.us@SD", "A Show")]),
                (url_b.to_string(), vec![program("ChannelB.us@SD", "B Show")]),
            ]),
            ..Default::default()
        });

        let service = IptvGuideService::new(repository, source.clone());
        assert_eq!(service.get_programs("channela.us").unwrap().len(), 1);
        assert_eq!(service.get_programs("channelb.us").unwrap().len(), 1);
        assert_eq!(source.program_fetches(), 2);
    }

    #[test]
    fn clear_cache_forces_refetch() {
        let url = "https://example.com/guide.xml";
        let repository = Arc::new(MockCatalogRepository::default().with_guides(vec![guide(
            "ChannelA.us",
            Some("SD"),
            url,
        )]));
        let source = Arc::new(MockProgramDataSource {
            programs_by_url: HashMap::from([(
                url.to_string(),
                vec![program("ChannelA.us@SD", "A Show")],
            )]),
            ..Default::default()
        });

        let service = IptvGuideService::new(repository, source.clone());
        service.get_programs("channela.us").unwrap();
        service.get_programs("channela.us").unwrap();
        assert_eq!(source.program_fetches(), 1);

        service.clear_cache();
        service.get_programs("channela.us").unwrap();
        assert_eq!(source.program_fetches(), 2);
    }

    #[test]
    fn failed_source_fetch_is_not_cached() {
        let url = "https://example.com/guide.xml";
        let repository = Arc::new(MockCatalogRepository::default().with_guides(vec![guide(
            "ChannelA.us",
            Some("SD"),
            url,
        )]));
        let source = Arc::new(MockProgramDataSource {
            programs_by_url: HashMap::from([(
                url.to_string(),
                vec![program("ChannelA.us@SD", "A Show")],
            )]),
            fail_programs: AtomicBool::new(true),
            ..Default::default()
        });

        let service = IptvGuideService::new(repository, source.clone());
        assert!(service.get_programs("channela.us").is_err());
        assert_eq!(source.program_fetches(), 1);

        source.fail_programs.store(false, Ordering::SeqCst);
        assert_eq!(service.get_programs("channela.us").unwrap().len(), 1);
        assert_eq!(source.program_fetches(), 2);
    }
}
