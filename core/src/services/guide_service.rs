use crate::domain::{Guide, Guides, Programs};
use crate::ports::ChannelDataSource;
use anyhow::{Result as Res, bail};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::fmt::Debug;
use std::sync::Arc;

/**
 * Retrieves the program outline (EPG schedule) for individual channels.
 *
 * The iptv-org catalog does not hold the schedules itself; `guides.json` maps
 * each channel to the XMLTV source(s) that carry its `<programme>` entries.
 * This service resolves that mapping and returns the parsed schedule for a
 * requested channel.
 */

pub trait GuideService: Debug + Send + Sync {
    /// Returns the full guide metadata (channel -> XMLTV source mappings).
    fn get_guides(&self) -> Res<Guides>;

    /// Returns the program outline for the given channel id.
    ///
    /// The returned `Program`s carry the guide-internal channel id (typically
    /// `{channel_id}@{feed_id}`) in `channel_id`.
    fn get_programs(&self, channel_id: &str) -> Res<Programs>;

    /// Drops all cached guide metadata and parsed program sources, so the next
    /// lookup re-fetches them from the data source.
    fn clear_cache(&self);
}

pub struct IptvGuideService {
    data_source: Arc<dyn ChannelDataSource>,
    /// Lazily-fetched guide metadata, cached after the first load.
    guides: RwLock<Option<Guides>>,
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
    pub fn new(data_source: Arc<dyn ChannelDataSource>) -> Self {
        Self {
            data_source,
            guides: RwLock::new(None),
            programs_by_source: RwLock::new(HashMap::new()),
        }
    }

    fn guides(&self) -> Res<Guides> {
        if let Some(guides) = self.guides.read().as_ref() {
            return Ok(guides.clone());
        }
        let guides = self.data_source.fetch_guides()?;
        *self.guides.write() = Some(guides.clone());
        Ok(guides)
    }

    /// Returns the parsed programs for an XMLTV source, fetching and caching it
    /// on first use. Only successful fetches are cached.
    fn programs_for_source(&self, source_url: &str) -> Res<Programs> {
        if let Some(cached) = self.programs_by_source.read().get(source_url) {
            return Ok(cached.clone());
        }
        let programs = self.data_source.fetch_programs(source_url)?;
        self.programs_by_source
            .write()
            .insert(source_url.to_string(), programs.clone());
        Ok(programs)
    }
}

impl GuideService for IptvGuideService {
    fn get_guides(&self) -> Res<Guides> {
        self.guides()
    }

    fn get_programs(&self, channel_id: &str) -> Res<Programs> {
        let channel_id = channel_id.to_ascii_lowercase();
        let guides = self.guides()?;

        let mut programs: Programs = Vec::new();
        let mut matched_guide = false;

        for guide in guides.iter().filter(|g| channel_matches(g, &channel_id)) {
            matched_guide = true;
            let Some(source) = pick_source(guide) else {
                continue;
            };
            let xmltv_id = xmltv_channel_id(guide);
            let fetched = self.programs_for_source(&source.url)?;
            programs.extend(
                fetched
                    .into_iter()
                    .filter(|p| p.channel_id.eq_ignore_ascii_case(&xmltv_id)),
            );
        }

        if !matched_guide {
            bail!("no guide found for channel '{channel_id}'");
        }

        Ok(programs)
    }

    fn clear_cache(&self) {
        *self.guides.write() = None;
        self.programs_by_source.write().clear();
    }
}

fn channel_matches(guide: &Guide, channel_id: &str) -> bool {
    guide
        .channel
        .as_deref()
        .is_some_and(|c| c.eq_ignore_ascii_case(channel_id))
}

/// The guide's internal XMLTV channel id: `{channel_id}@{feed_id}`, or just
/// `{channel_id}` when no feed is bound.
fn xmltv_channel_id(guide: &Guide) -> String {
    match (&guide.channel, &guide.feed) {
        (Some(channel), Some(feed)) => format!("{channel}@{feed}"),
        (Some(channel), None) => channel.clone(),
        (None, _) => String::new(),
    }
}

/// Prefer a plain XML source; fall back to the first available source of any
/// format. Returns `None` when the guide has no sources.
fn pick_source(guide: &Guide) -> Option<&crate::domain::GuideSource> {
    guide
        .sources
        .iter()
        .find(|s| s.format.eq_ignore_ascii_case("XML"))
        .or_else(|| guide.sources.first())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{GuideSource, Program};
    use anyhow::Result as Res;
    use chrono::{DateTime, Utc};
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// Test double backing `ChannelDataSource`, holding guides and, per source
    /// URL, the programs returned for it.
    #[derive(Debug, Default)]
    struct MockDataSource {
        guides: Guides,
        programs_by_url: HashMap<String, Programs>,
        guide_fetches: AtomicUsize,
        program_fetches: AtomicUsize,
        fail_programs: AtomicBool,
    }

    impl MockDataSource {
        fn guide_fetches(&self) -> usize {
            self.guide_fetches.load(Ordering::SeqCst)
        }

        fn program_fetches(&self) -> usize {
            self.program_fetches.load(Ordering::SeqCst)
        }
    }

    impl ChannelDataSource for MockDataSource {
        fn fetch_channels(&self) -> Res<crate::domain::Channels> {
            Ok(vec![])
        }
        fn fetch_feeds(&self) -> Res<crate::domain::Feeds> {
            Ok(vec![])
        }
        fn fetch_streams(&self) -> Res<crate::domain::Streams> {
            Ok(vec![])
        }
        fn fetch_countries(&self) -> Res<crate::domain::Countries> {
            Ok(vec![])
        }
        fn fetch_languages(&self) -> Res<crate::domain::Languages> {
            Ok(vec![])
        }
        fn fetch_guides(&self) -> Res<Guides> {
            self.guide_fetches.fetch_add(1, Ordering::SeqCst);
            Ok(self.guides.clone())
        }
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
        fn fetch_categories(&self) -> Res<crate::domain::Categories> {
            Ok(vec![])
        }
        fn fetch_logos(&self) -> Res<crate::domain::Logos> {
            Ok(vec![])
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

        let source = Arc::new(MockDataSource {
            guides: vec![guide("24HourFreeMovies.us", Some("SD"), url)],
            programs_by_url: HashMap::from([(
                url.to_string(),
                vec![
                    program(xmltv_id, "Scott Jennings"),
                    program("OtherChannel.us@SD", "Unrelated"),
                ],
            )]),
            ..Default::default()
        });

        let service = IptvGuideService::new(source);
        let programs = service
            .get_programs("24hourfreemovies.us")
            .expect("programs");

        assert_eq!(programs.len(), 1);
        assert_eq!(programs[0].title, "Scott Jennings");
    }

    #[test]
    fn get_programs_errors_for_unknown_channel() {
        let source = Arc::new(MockDataSource::default());
        let service = IptvGuideService::new(source);
        assert!(service.get_programs("missing.channel").is_err());
    }

    #[test]
    fn get_guides_is_cached_after_first_call() {
        let source = Arc::new(MockDataSource {
            guides: vec![guide("BBCOne.uk", None, "https://example.com/bbc.xml")],
            programs_by_url: HashMap::new(),
            ..Default::default()
        });
        let service = IptvGuideService::new(source.clone());
        assert_eq!(service.get_guides().unwrap().len(), 1);
        assert_eq!(service.get_guides().unwrap().len(), 1);
        assert_eq!(source.guide_fetches(), 1);
        assert_eq!(service.get_programs("bbcone.uk").unwrap().len(), 0);
    }

    #[test]
    fn program_source_is_fetched_once_and_shared_across_channels() {
        let url = "https://example.com/us/guide.xml";
        let source = Arc::new(MockDataSource {
            guides: vec![
                guide("ChannelA.us", Some("SD"), url),
                guide("ChannelB.us", Some("SD"), url),
            ],
            programs_by_url: HashMap::from([(
                url.to_string(),
                vec![
                    program("ChannelA.us@SD", "A Show"),
                    program("ChannelB.us@SD", "B Show"),
                ],
            )]),
            ..Default::default()
        });

        let service = IptvGuideService::new(source.clone());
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
        let source = Arc::new(MockDataSource {
            guides: vec![
                guide("ChannelA.us", Some("SD"), url_a),
                guide("ChannelB.us", Some("SD"), url_b),
            ],
            programs_by_url: HashMap::from([
                (url_a.to_string(), vec![program("ChannelA.us@SD", "A Show")]),
                (url_b.to_string(), vec![program("ChannelB.us@SD", "B Show")]),
            ]),
            ..Default::default()
        });

        let service = IptvGuideService::new(source.clone());
        assert_eq!(service.get_programs("channela.us").unwrap().len(), 1);
        assert_eq!(service.get_programs("channelb.us").unwrap().len(), 1);
        assert_eq!(source.program_fetches(), 2);
    }

    #[test]
    fn clear_cache_forces_refetch() {
        let url = "https://example.com/guide.xml";
        let source = Arc::new(MockDataSource {
            guides: vec![guide("ChannelA.us", Some("SD"), url)],
            programs_by_url: HashMap::from([(
                url.to_string(),
                vec![program("ChannelA.us@SD", "A Show")],
            )]),
            ..Default::default()
        });

        let service = IptvGuideService::new(source.clone());
        service.get_programs("channela.us").unwrap();
        service.get_programs("channela.us").unwrap();
        assert_eq!(source.program_fetches(), 1);
        assert_eq!(source.guide_fetches(), 1);

        service.clear_cache();
        service.get_programs("channela.us").unwrap();
        assert_eq!(source.program_fetches(), 2);
        assert_eq!(source.guide_fetches(), 2);
    }

    #[test]
    fn failed_source_fetch_is_not_cached() {
        let url = "https://example.com/guide.xml";
        let source = Arc::new(MockDataSource {
            guides: vec![guide("ChannelA.us", Some("SD"), url)],
            programs_by_url: HashMap::from([(
                url.to_string(),
                vec![program("ChannelA.us@SD", "A Show")],
            )]),
            fail_programs: AtomicBool::new(true),
            ..Default::default()
        });

        let service = IptvGuideService::new(source.clone());
        assert!(service.get_programs("channela.us").is_err());
        assert_eq!(source.program_fetches(), 1);

        source.fail_programs.store(false, Ordering::SeqCst);
        assert_eq!(service.get_programs("channela.us").unwrap().len(), 1);
        assert_eq!(source.program_fetches(), 2);
    }
}
