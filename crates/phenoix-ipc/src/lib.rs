#![forbid(unsafe_code)]

//! Versioned, bounded local broker IPC and Phenoix-owned URI routing.
//! The Windows named-pipe transport inherits the current user's default DACL and rejects remote clients.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

pub const PROTOCOL_VERSION: u16 = 1;
pub const MAX_FRAME_BYTES: usize = 16 * 1024;
/// Shared broker/UI worker startup nonce environment-variable name.
pub const WORKER_NONCE_ENV: &str = "PHOINEX_WORKER_NONCE";

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum IpcError {
    #[error("URI is not a supported Phenoix command")]
    UnsupportedUri,
    #[error("place ID is invalid")]
    InvalidPlaceId,
    #[error("IPC frame length is invalid")]
    InvalidFrameLength,
    #[error("IPC frame is malformed or uses an unsupported version")]
    InvalidFrame,
    #[error("IPC payload exceeds the 16 KiB limit")]
    FrameTooLarge,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhenoixCommand {
    Focus,
    OpenPlace { place_id: u64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case", deny_unknown_fields)]
pub enum BrokerCommand {
    Focus,
    OpenPlace { place_id: u64 },
    Park,
    Exit,
    WorkerHello { nonce: String },
    WorkerFailed { message: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrokerRequest {
    pub version: u16,
    pub request_id: u64,
    pub command: BrokerCommand,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrokerResponse {
    pub version: u16,
    pub request_id: u64,
    pub ok: bool,
    pub message: String,
}

impl BrokerRequest {
    pub fn new(request_id: u64, command: BrokerCommand) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            request_id,
            command,
        }
    }
}

impl BrokerResponse {
    pub fn success(request_id: u64, message: impl Into<String>) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            request_id,
            ok: true,
            message: message.into(),
        }
    }

    pub fn failure(request_id: u64, message: impl Into<String>) -> Self {
        Self {
            version: PROTOCOL_VERSION,
            request_id,
            ok: false,
            message: message.into(),
        }
    }
}

/// Encodes JSON as a four-byte little-endian length-prefixed message.
pub fn encode_frame<T: Serialize>(message: &T) -> Result<Vec<u8>, IpcError> {
    let payload = serde_json::to_vec(message).map_err(|_| IpcError::InvalidFrame)?;
    if payload.is_empty() {
        return Err(IpcError::InvalidFrameLength);
    }
    if payload.len() > MAX_FRAME_BYTES {
        return Err(IpcError::FrameTooLarge);
    }
    let mut frame = Vec::with_capacity(4 + payload.len());
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

/// Validates a complete frame before decoding its JSON payload.
pub fn decode_frame<T: for<'de> Deserialize<'de>>(frame: &[u8]) -> Result<T, IpcError> {
    if frame.len() < 4 {
        return Err(IpcError::InvalidFrameLength);
    }
    let length = u32::from_le_bytes(
        frame[..4]
            .try_into()
            .map_err(|_| IpcError::InvalidFrameLength)?,
    ) as usize;
    if length == 0 {
        return Err(IpcError::InvalidFrameLength);
    }
    if length > MAX_FRAME_BYTES {
        return Err(IpcError::FrameTooLarge);
    }
    if frame.len() != length + 4 {
        return Err(IpcError::InvalidFrameLength);
    }
    serde_json::from_slice(&frame[4..]).map_err(|_| IpcError::InvalidFrame)
}

/// Strictly accepts only the Phenoix-owned URI scheme; it never handles Roblox's protocol.
pub fn parse_phenoix_uri(input: &str) -> Result<PhenoixCommand, IpcError> {
    if input.len() > 2048 {
        return Err(IpcError::UnsupportedUri);
    }
    let url = Url::parse(input).map_err(|_| IpcError::UnsupportedUri)?;
    if url.scheme() != "phenoix"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.fragment().is_some()
    {
        return Err(IpcError::UnsupportedUri);
    }

    match url.host_str() {
        Some("focus") if url.query().is_none() && url.path().is_empty() => {
            Ok(PhenoixCommand::Focus)
        }
        Some("launch") if url.path().is_empty() => {
            let mut place_id = None;
            for (key, value) in url.query_pairs() {
                if key != "place_id" || place_id.is_some() {
                    return Err(IpcError::UnsupportedUri);
                }
                place_id = Some(value.parse::<u64>().map_err(|_| IpcError::InvalidPlaceId)?);
            }
            Ok(PhenoixCommand::OpenPlace {
                place_id: place_id
                    .filter(|value| *value > 0)
                    .ok_or(IpcError::InvalidPlaceId)?,
            })
        }
        _ => Err(IpcError::UnsupportedUri),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_nonce_environment_name_is_centralised() {
        assert_eq!(WORKER_NONCE_ENV, "PHOINEX_WORKER_NONCE");
    }

    #[test]
    fn parses_only_phenoix_owned_commands() {
        assert_eq!(
            parse_phenoix_uri("phenoix://focus").unwrap(),
            PhenoixCommand::Focus
        );
        assert_eq!(
            parse_phenoix_uri("phenoix://launch?place_id=1818").unwrap(),
            PhenoixCommand::OpenPlace { place_id: 1818 }
        );
        assert!(parse_phenoix_uri("roblox-player:1+launchmode:app").is_err());
        assert!(parse_phenoix_uri("phenoix://launch?place_id=0").is_err());
        assert!(parse_phenoix_uri("phenoix://launch?place_id=1&place_id=2").is_err());
        assert!(parse_phenoix_uri("phenoix://focus?unexpected=1").is_err());
        assert!(parse_phenoix_uri("phenoix://focus#fragment").is_err());
    }

    #[test]
    fn request_round_trips_through_bounded_frame() {
        let request = BrokerRequest::new(42, BrokerCommand::OpenPlace { place_id: 1818 });
        let frame = encode_frame(&request).unwrap();
        let decoded: BrokerRequest = decode_frame(&frame).unwrap();
        assert_eq!(decoded, request);
    }

    #[test]
    fn rejects_incomplete_oversized_and_trailing_frames() {
        assert_eq!(
            decode_frame::<BrokerRequest>(&[]),
            Err(IpcError::InvalidFrameLength)
        );
        assert_eq!(
            decode_frame::<BrokerRequest>(&[2, 0, 0, 0, b'x']),
            Err(IpcError::InvalidFrameLength)
        );
        let mut oversized = (MAX_FRAME_BYTES as u32 + 1).to_le_bytes().to_vec();
        oversized.resize(4 + MAX_FRAME_BYTES + 1, 0);
        assert_eq!(
            decode_frame::<BrokerRequest>(&oversized),
            Err(IpcError::FrameTooLarge)
        );
        let mut frame = encode_frame(&BrokerRequest::new(1, BrokerCommand::Focus)).unwrap();
        frame.push(0);
        assert_eq!(
            decode_frame::<BrokerRequest>(&frame),
            Err(IpcError::InvalidFrameLength)
        );
    }

    #[test]
    fn worker_hello_round_trips_through_bounded_frame() {
        let request = BrokerRequest::new(
            7,
            BrokerCommand::WorkerHello {
                nonce: "0123456789abcdef0123456789abcdef".to_owned(),
            },
        );
        let frame = encode_frame(&request).unwrap();
        let decoded: BrokerRequest = decode_frame(&frame).unwrap();
        assert_eq!(decoded, request);

        let failed = BrokerRequest::new(
            8,
            BrokerCommand::WorkerFailed {
                message: "The dashboard renderer could not initialise.".to_owned(),
            },
        );
        let frame = encode_frame(&failed).unwrap();
        let decoded: BrokerRequest = decode_frame(&frame).unwrap();
        assert_eq!(decoded, failed);
    }

    #[test]
    fn rejects_unknown_fields() {
        let unknown = br#"{"version":1,"request_id":1,"command":"focus","extra":true}"#;
        let mut frame = (unknown.len() as u32).to_le_bytes().to_vec();
        frame.extend_from_slice(unknown);
        assert_eq!(
            decode_frame::<BrokerRequest>(&frame),
            Err(IpcError::InvalidFrame)
        );
    }
}
