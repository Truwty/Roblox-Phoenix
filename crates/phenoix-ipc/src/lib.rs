#![forbid(unsafe_code)]

//! Strict URI routing. The app does not take over Roblox's own roblox-player protocol.

use thiserror::Error;
use url::Url;

#[derive(Debug, Error)]
pub enum IpcError {
    #[error("URI is not a supported Phenoix command")]
    UnsupportedUri,
    #[error("place ID is invalid")]
    InvalidPlaceId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhenoixCommand {
    Focus,
    OpenPlace { place_id: u64 },
}

pub fn parse_phenoix_uri(input: &str) -> Result<PhenoixCommand, IpcError> {
    let url = Url::parse(input).map_err(|_| IpcError::UnsupportedUri)?;
    if url.scheme() != "phenoix" {
        return Err(IpcError::UnsupportedUri);
    }

    match url.host_str() {
        Some("focus") => Ok(PhenoixCommand::Focus),
        Some("launch") => {
            let place_id = url
                .query_pairs()
                .find(|(key, _)| key == "place_id")
                .and_then(|(_, value)| value.parse::<u64>().ok())
                .filter(|value| *value > 0)
                .ok_or(IpcError::InvalidPlaceId)?;
            Ok(PhenoixCommand::OpenPlace { place_id })
        }
        _ => Err(IpcError::UnsupportedUri),
    }
}
