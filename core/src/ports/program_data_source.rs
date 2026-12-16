use crate::domain::program::Programs;
use anyhow::Result as Res;
use std::fmt::Debug;

/**
 * Describes how the library retrieves program schedules from external XMLTV
 * sources referenced by guide metadata.
 */
pub trait ProgramDataSource: Debug + Send + Sync {
    // Retrieves and parses the program schedule ("program outline") from
    // the given XMLTV source URL, returning the `<programme>` entries found.
    fn fetch_programs(&self, source_url: &str) -> Res<Programs>;
}
