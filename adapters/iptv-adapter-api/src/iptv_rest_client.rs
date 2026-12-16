use crate::HttpClient;
use crate::dto::{
    CategoryDTO, ChannelDTO, CountryDTO, FeedDTO, GuideDTO, LanguageDTO, LogoDTO, StreamDTO,
};
use anyhow::Result as Res;
use core::domain::{
    Categories, channel::Channels, country::Countries, feed::Feeds, guide::Guides,
    language::Languages, program::Programs, stream::Streams,
};
use core::ports::{ChannelDataSource, ProgramDataSource};
use std::io::BufReader;
use std::sync::Arc;

/**
 * This struct defines the rest client for IPTV HTTP API.
 * It provides the concrete implementation for ChannelDataSource.
 */
#[derive(Debug)]
pub struct IptvRestClient {
    client: Arc<HttpClient>,
}

impl IptvRestClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        let client = Arc::new(HttpClient::new(base_url));
        Self { client }
    }
}

impl ChannelDataSource for IptvRestClient {
    fn fetch_channels(&self) -> Res<Channels> {
        let path = "/channels.json";
        let query: Option<&()> = None;
        let channels = self.client.get_stream(path, query, |dto: ChannelDTO| {
            crate::mapper::map_channel_dto(dto)
        })?;
        Ok(channels)
    }

    fn fetch_feeds(&self) -> Res<Feeds> {
        let path = "/feeds.json";
        let query: Option<&()> = None;
        let feeds = self
            .client
            .get_stream(path, query, |dto: FeedDTO| crate::mapper::map_feed_dto(dto))?;
        Ok(feeds)
    }

    fn fetch_streams(&self) -> Res<Streams> {
        let path = "/streams.json";
        let query: Option<&()> = None;
        let streams = self.client.get_stream(path, query, |dto: StreamDTO| {
            crate::mapper::map_stream_dto(dto)
        })?;
        Ok(streams)
    }

    fn fetch_countries(&self) -> Res<Countries> {
        let path = "/countries.json";
        let query: Option<&()> = None;
        let countries = self.client.get_stream(path, query, |dto: CountryDTO| {
            crate::mapper::map_country_dto(dto)
        })?;
        Ok(countries)
    }

    fn fetch_languages(&self) -> Res<Languages> {
        let path = "/languages.json";
        let query: Option<&()> = None;
        let languages = self.client.get_stream(path, query, |dto: LanguageDTO| {
            crate::mapper::map_language_dto(dto)
        })?;
        Ok(languages)
    }

    fn fetch_categories(&self) -> Res<Categories> {
        let path = "/categories.json";
        let query: Option<&()> = None;
        let categories = self.client.get_stream(path, query, |dto: CategoryDTO| {
            crate::mapper::map_category_dto(dto)
        })?;
        Ok(categories)
    }

    fn fetch_guides(&self) -> Res<Guides> {
        let path = "/guides.json";
        let query: Option<&()> = None;
        let guides = self.client.get_stream(path, query, |dto: GuideDTO| {
            crate::mapper::map_guide_dto(dto)
        })?;
        Ok(guides)
    }

    fn fetch_logos(&self) -> Res<core::domain::logo::Logos> {
        let path = "/logos.json";
        let query: Option<&()> = None;
        let logos = self
            .client
            .get_stream(path, query, |dto: LogoDTO| crate::mapper::map_logo_dto(dto))?;
        Ok(logos)
    }
}

impl ProgramDataSource for IptvRestClient {
    fn fetch_programs(&self, source_url: &str) -> Res<Programs> {
        let response = self.client.get_absolute(source_url)?;
        let reader = BufReader::new(response);
        crate::xmltv::parse_xmltv(reader)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, NaiveDate, Utc};
    use core::domain::{
        Channel, Country, Feed, Guide, GuideSource, Language, Logo, Program, Stream,
    };
    use httpmock::MockServer;
    use httpmock::prelude::{GET, Method};
    use serde_json::{Value, json};
    use std::str::FromStr;

    struct TestServer {
        server: MockServer,
    }

    impl TestServer {
        fn start() -> Self {
            Self {
                server: MockServer::start(),
            }
        }

        fn register_resource<T: Into<Value>>(
            &self,
            url: impl Into<String>,
            method: Method,
            response: T,
        ) {
            self.server.mock(|when, then| {
                when.method(method).path(url);
                then.status(200).json_body(response);
            });
        }

        fn base_url(&self) -> String {
            format!("http://{}", self.server.address())
        }
    }

    #[test]
    fn test_fetch_channels_success() {
        let server = TestServer::start();
        server.register_resource(
            "/channels.json",
            GET,
            json!([{
                "id": "channel-1",
                "name": "France 3",
                "alt_names": ["France 3 Paris"],
                "categories": ["general"],
                "country": "FR",
                "is_nsfw": false,
                "launched": "1992-09-07",
                "closed": null,
                "website": "https://www.france.tv/france-3/",
                "network": "France Télévisions",
                "owners": ["FranceAlpha"],
                "replaced_by": null
            }]),
        );

        let client = IptvRestClient::new(server.base_url());
        let channels = client.fetch_channels().unwrap();

        assert_eq!(
            channels,
            vec![Arc::new(Channel {
                id: "channel-1".to_string(),
                name: "france 3".to_string(),
                alt_names: vec!["france 3 paris".to_string()],
                category_ids: vec!["general".to_string()],
                country_code: "FR".to_string(),
                is_nsfw: false,
                launched: Some(NaiveDate::from_str("1992-09-07").unwrap()),
                closed: None,
                website: "https://www.france.tv/france-3/".to_string(),
                network: "France Télévisions".to_string(),
            })]
        );
    }

    #[test]
    fn test_fetch_feeds_success() {
        let server = TestServer::start();
        server.register_resource(
            "/feeds.json",
            GET,
            json!([{
                "id": "feed-1",
                "channel": "channel-1",
                "name": "France 3 Paris IDF",
                "broadcast_area": ["ParisIleDeFrance"],
                "languages": ["fr"],
                "alt_names": ["channel1"],
                "is_main": false,
                "timezones": ["Europe/Paris"],
                "format": "576i"
            }]),
        );

        let client = IptvRestClient::new(server.base_url());
        let feeds = client.fetch_feeds().unwrap();

        assert_eq!(
            feeds,
            vec![Arc::new(Feed {
                id: "feed-1".to_string(),
                channel_id: "channel-1".to_string(),
                name: "france 3 paris idf".to_string(),
                broadcast_codes: vec!["ParisIleDeFrance".to_string()],
                language_codes: vec!["fr".to_string()],
                is_main: false,
            })]
        );
    }

    #[test]
    fn test_fetch_streams_success() {
        let server = TestServer::start();
        server.register_resource(
            "/streams.json",
            GET,
            json!([{
                "channel": "channel-1",
                "feed": "feed-1",
                "url": "https://example.com/stream.m3u8",
                "quality": "720p",
                "referrer": "https://example.com",
                "title": "France 3",
                "user_agent": "Mozilla/5.0"
            }]),
        );

        let client = IptvRestClient::new(server.base_url());
        let streams = client.fetch_streams().unwrap();

        assert_eq!(
            streams,
            vec![Arc::new(Stream {
                channel_id: "channel-1".to_string(),
                feed_id: "feed-1".to_string(),
                url: "https://example.com/stream.m3u8".to_string(),
                quality: "720p".to_string(),
                referrer: "https://example.com".to_string(),
                title: "France 3".to_string(),
                user_agent: "Mozilla/5.0".to_string(),
            })]
        );
    }

    #[test]
    fn test_fetch_countries_success() {
        let server = TestServer::start();
        server.register_resource(
            "/countries.json",
            GET,
            json!([{
                "code": "FR",
                "name": "France",
                "languages": ["fr"],
                "flag": "🇫🇷"
            }]),
        );

        let client = IptvRestClient::new(server.base_url());
        let countries = client.fetch_countries().unwrap();

        assert_eq!(
            countries,
            vec![Arc::new(Country {
                code: "fr".to_string(),
                name: "france".to_string(),
                languages: vec!["fr".to_string()],
                flag_url: "🇫🇷".to_string(),
            })]
        );
    }

    #[test]
    fn test_fetch_languages_success() {
        let server = TestServer::start();
        server.register_resource(
            "/languages.json",
            GET,
            json!([{
                "code": "fr",
                "name": "French"
            }]),
        );

        let client = IptvRestClient::new(server.base_url());
        let languages = client.fetch_languages().unwrap();

        assert_eq!(
            languages,
            vec![Arc::new(Language {
                code: "fr".to_string(),
                name: "french".to_string(),
            })]
        );
    }

    #[test]
    fn test_fetch_logos_success() {
        let server = TestServer::start();
        server.register_resource(
            "/logos.json",
            GET,
            json!([{
                "channel": "002RadioTV.do",
                "feed": null,
                "in_use": true,
                "tags": [],
                "width": 334,
                "height": 210,
                "format": "PNG",
                "url": "https://i.imgur.com/7oNe8xj.png"
            }]),
        );

        let client = IptvRestClient::new(server.base_url());
        let logos = client.fetch_logos().unwrap();

        assert_eq!(
            logos,
            vec![Arc::new(Logo {
                channel: "002radiotv.do".to_string(),
                format: "png".to_string(),
                url: "https://i.imgur.com/7oNe8xj.png".to_string(),
                width: 334,
                height: 210,
            })]
        );
    }

    #[test]
    fn test_fetch_guides_success() {
        let server = TestServer::start();
        server.register_resource(
            "/guides.json",
            GET,
            json!([{
                "channel": "24HourFreeMovies.us",
                "feed": "SD",
                "site": "example.com",
                "site_id": "24hfree",
                "site_name": "24 Hour Free Movies",
                "lang": "en",
                "sources": [
                    {
                        "host": "example.com/us/",
                        "url": "https://example.com/us/guide.xml",
                        "format": "XML"
                    }
                ]
            }]),
        );

        let client = IptvRestClient::new(server.base_url());
        let guides = client.fetch_guides().unwrap();

        assert_eq!(
            guides,
            vec![Arc::new(Guide {
                channel: Some("24HourFreeMovies.us".to_string()),
                feed: Some("SD".to_string()),
                site: "example.com".to_string(),
                site_id: "24hfree".to_string(),
                site_name: "24 Hour Free Movies".to_string(),
                lang: "en".to_string(),
                sources: vec![GuideSource {
                    host: "example.com/us/".to_string(),
                    url: "https://example.com/us/guide.xml".to_string(),
                    format: "XML".to_string(),
                }],
            })]
        );
    }

    #[test]
    fn test_fetch_programs_success() {
        let server = TestServer::start();
        let xml = r#"<?xml version="1.0" encoding="UTF-8" ?><tv>
<programme start="20261214000000 +0000" stop="20261214020000 +0000" channel="24HourFreeMovies.us@SD">
<title lang="en">Scott Jennings</title>
</programme>
</tv>"#;
        server.server.mock(|when, then| {
            when.method(GET).path("/guide.xml");
            then.status(200).body(xml);
        });

        let client = IptvRestClient::new(server.base_url());
        let source_url = format!("http://{}/guide.xml", server.server.address());
        let programs = client.fetch_programs(&source_url).unwrap();

        assert_eq!(programs.len(), 1);
        assert_eq!(programs[0].channel_id, "24HourFreeMovies.us@SD");
        assert_eq!(programs[0].title, "Scott Jennings");
        assert_eq!(
            programs[0].start,
            DateTime::parse_from_rfc3339("2026-12-14T00:00:00+00:00")
                .unwrap()
                .with_timezone(&Utc)
        );
    }
}
