use serde::{Deserialize, Serialize};
use std::sync::Arc;

/**
 * The program guide (EPG) metadata. This describes where the schedule
 * ("program outline") for a given channel can be retrieved from.
 *
 * The iptv-org API exposes this via `guides.json`: each entry maps a channel
 * (and optionally a feed) to one or more sources, each of which points at an
 * XMLTV document that contains the actual `<programme>` entries.
 */

/// A single source of a guide: an XMLTV document served over HTTP.
#[derive(Debug, Deserialize, PartialEq, Serialize, Clone)]
pub struct GuideSource {
    /// The host directory the source lives under (e.g. "epg.kanya.io/us/").
    pub host: String,
    /// The full URL of the XMLTV document.
    pub url: String,
    /// The encoding of the source: either "XML" (plain) or "GZIP" (compressed).
    pub format: String,
}

/// Maps a channel (and optionally a feed) to the sources of its program guide.
#[derive(Debug, Deserialize, PartialEq, Serialize, Clone)]
pub struct Guide {
    /// The iptv-org channel id this guide entry describes, if bound to a
    /// channel (entries that only describe a site-level feed may have none).
    pub channel: Option<String>,
    /// The feed id within the channel, if any.
    pub feed: Option<String>,
    /// Domain of the site the schedule was sourced from.
    pub site: String,
    /// The channel id as used by the originating site.
    pub site_id: String,
    /// The channel name as used by the originating site.
    pub site_name: String,
    /// Language of the guide (ISO 639-1 code).
    pub lang: String,
    /// Available sources (XMLTV documents) for this guide.
    pub sources: Vec<GuideSource>,
}

pub type Guides = Vec<Arc<Guide>>;
