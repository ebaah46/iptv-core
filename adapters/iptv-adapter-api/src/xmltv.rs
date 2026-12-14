use anyhow::{Result as Res, anyhow, bail};
use chrono::{DateTime, Utc};

use core::domain::{Program, Programs};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use std::borrow::Cow;
use std::io::BufRead;
use std::sync::Arc;

/**
 * Parses the XMLTV program guide format (https://github.com/XMLTV/xmltv)
 * into domain `Program` values.
 *
 * We only care about the `<programme>` elements, which carry the schedule of a
 * single channel: `start`/`stop` timestamps, a `channel` id, and child
 * `<title>`/`<desc>` elements. Parsing is done in a streaming fashion so that
 * large guide documents do not need to be loaded fully into memory.
 */

pub fn parse_xmltv<R: BufRead>(input: R) -> Res<Programs> {
    let mut reader = Reader::from_reader(input);
    let mut programs: Programs = Vec::new();
    let mut buf = Vec::new();

    // State for the `<programme>` element currently being assembled.
    let mut channel: Option<String> = None;
    let mut start: Option<DateTime<Utc>> = None;
    let mut stop: Option<DateTime<Utc>> = None;
    let mut title = String::new();
    let mut description = String::new();
    let mut text_target = TextTarget::None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => match e.local_name().as_ref() {
                b"programme" => {
                    channel = attribute(e, b"channel");
                    start = attribute(e, b"start").and_then(|s| parse_xmltv_datetime(&s));
                    stop = attribute(e, b"stop").and_then(|s| parse_xmltv_datetime(&s));
                    title.clear();
                    description.clear();
                }
                b"title" => text_target = TextTarget::Title,
                b"desc" => text_target = TextTarget::Description,
                _ => {}
            },
            Ok(Event::Text(ref t)) => {
                let text = t
                    .unescape()
                    .map_err(|e| anyhow!("failed to unescape XML text: {e}"))?;
                let text = text.trim();
                if text.is_empty() {
                    continue;
                }
                match text_target {
                    TextTarget::Title => title.push_str(text),
                    TextTarget::Description => {
                        if !description.is_empty() {
                            description.push(' ');
                        }
                        description.push_str(text);
                    }
                    TextTarget::None => {}
                }
            }
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                b"title" | b"desc" => text_target = TextTarget::None,
                b"programme" => {
                    if let (Some(ch), Some(st), Some(sp)) =
                        (channel.take(), start.take(), stop.take())
                    {
                        programs.push(Arc::new(Program {
                            channel_id: ch,
                            title: std::mem::take(&mut title),
                            description: std::mem::take(&mut description),
                            start: st,
                            stop: sp,
                        }));
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => bail!("failed to parse XMLTV document: {e}"),
            _ => {}
        }
        buf.clear();
    }

    Ok(programs)
}

#[derive(Clone, Copy, PartialEq)]
enum TextTarget {
    None,
    Title,
    Description,
}

/// The leaf element whose text we are currently capturing.
fn attribute(e: &BytesStart, name: &[u8]) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|attr| attr.key.as_ref() == name)
        .and_then(|attr| attr.unescape_value().ok())
        .map(|value: Cow<'_, str>| value.into_owned())
}

/// XMLTV timestamps are `YYYYMMDDHHMMSS +ZZZZ` (the offset is optional in the
/// wild). We parse to a fixed offset then normalize to UTC for storage.
fn parse_xmltv_datetime(raw: &str) -> Option<DateTime<Utc>> {
    const FORMATS: [&str; 2] = ["%Y%m%d%H%M%S %z", "%Y%m%d%H%M%S"];

    for format in FORMATS {
        if format.ends_with("%z") {
            if let Ok(dt) = DateTime::parse_from_str(raw, format) {
                return Some(dt.with_timezone(&Utc));
            }
        } else if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(raw, format) {
            return Some(DateTime::from_naive_utc_and_offset(naive, Utc));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn parses_programme_elements_into_programs() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8" ?>
<tv date="20261214">
  <channel id="24HourFreeMovies.us@SD">
    <display-name>24 Hour Free Movies</display-name>
  </channel>
  <programme start="20261214000000 +0000" stop="20261214020000 +0000" channel="24HourFreeMovies.us@SD">
    <title lang="en">Scott Jennings</title>
    <desc lang="en">An interview programme.</desc>
  </programme>
  <programme start="20261214020000 +0000" stop="20261214030000 +0000" channel="24HourFreeMovies.us@SD">
    <title lang="en">Larry Elder</title>
  </programme>
</tv>"#;

        let programs = parse_xmltv(Cursor::new(xml)).unwrap();

        assert_eq!(programs.len(), 2);

        let first = &programs[0];
        assert_eq!(first.channel_id, "24HourFreeMovies.us@SD");
        assert_eq!(first.title, "Scott Jennings");
        assert_eq!(first.description, "An interview programme.");
        assert_eq!(
            first.start,
            DateTime::parse_from_rfc3339("2026-12-14T00:00:00+00:00")
                .unwrap()
                .with_timezone(&Utc)
        );
        assert_eq!(
            first.stop,
            DateTime::parse_from_rfc3339("2026-12-14T02:00:00+00:00")
                .unwrap()
                .with_timezone(&Utc)
        );

        let second = &programs[1];
        assert_eq!(second.title, "Larry Elder");
        assert_eq!(second.description, "");
    }

    #[test]
    fn handles_missing_channel_and_unparseable_times() {
        let xml = r#"<tv>
  <programme start="not-a-time" stop="also-bad">
    <title>Ignored</title>
  </programme>
  <programme start="20261214010000 +0000" stop="20261214020000 +0000" channel="SomeChannel.uk">
    <title>Kept</title>
  </programme>
</tv>"#;

        let programs = parse_xmltv(Cursor::new(xml)).unwrap();
        assert_eq!(programs.len(), 1);
        assert_eq!(programs[0].title, "Kept");
    }

    #[test]
    fn skips_programmes_with_missing_channel_attribute() {
        let xml = r#"<tv>
  <programme start="20261214000000 +0000" stop="20261214010000 +0000">
    <title>No channel</title>
  </programme>
</tv>"#;

        let programs = parse_xmltv(Cursor::new(xml)).unwrap();
        assert!(programs.is_empty());
    }
}
