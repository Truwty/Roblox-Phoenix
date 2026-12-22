#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

//! Per-application volume control for the official Roblox Player using Windows Core Audio sessions.
//! This module never changes the system master volume or another process's audio session.

use std::{io, thread};
use thiserror::Error;
use windows::{
    Win32::{
        Media::Audio::{
            IAudioSessionControl2, IAudioSessionEnumerator, IAudioSessionManager2,
            IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator, eMultimedia, eRender,
        },
        System::Com::{
            CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
        },
    },
    core::{Error as ComError, GUID, Interface},
};

#[derive(Debug, Error)]
pub enum AudioBusError {
    #[error("Roblox Player has no active Windows audio session")]
    NoActiveRobloxSession,
    #[error("volume must be between 0 and 100")]
    InvalidVolume,
    #[error("Windows Core Audio operation failed: {0}")]
    CoreAudio(#[from] ComError),
    #[error("could not start audio control worker: {0}")]
    WorkerStart(#[from] io::Error),
    #[error("audio control worker terminated unexpectedly")]
    WorkerPanicked,
}

struct ComApartment;

impl ComApartment {
    fn initialise() -> Result<Self, AudioBusError> {
        // SAFETY: this is a dedicated worker thread and this guard balances successful COM init.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for ComApartment {
    fn drop(&mut self) {
        // SAFETY: this guard is created only after CoInitializeEx succeeds on this thread.
        unsafe { CoUninitialize() };
    }
}

fn run_on_audio_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, AudioBusError> + Send + 'static,
) -> Result<T, AudioBusError> {
    thread::Builder::new()
        .name("phenoix-core-audio".to_owned())
        .spawn(work)?
        .join()
        .map_err(|_| AudioBusError::WorkerPanicked)?
}

/// Reads the volume of the first active audio session owned by the official Roblox Player.
pub fn read_roblox_volume_percent() -> Result<u8, AudioBusError> {
    run_on_audio_thread(read_volume_on_worker)
}

/// Sets all active audio sessions owned by the official Roblox Player process.
/// Other applications and the system master volume are not touched.
pub fn set_roblox_volume_percent(percent: u8) -> Result<usize, AudioBusError> {
    if percent > 100 {
        return Err(AudioBusError::InvalidVolume);
    }
    run_on_audio_thread(move || set_volume_on_worker(percent))
}

fn enumerate_roblox_sessions() -> Result<(ComApartment, IAudioSessionEnumerator), AudioBusError> {
    let apartment = ComApartment::initialise()?;
    // SAFETY: COM is initialised on this dedicated worker thread.
    let devices: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    // SAFETY: the default multimedia render endpoint is queried only for its audio sessions.
    let device = unsafe { devices.GetDefaultAudioEndpoint(eRender, eMultimedia)? };
    // SAFETY: the endpoint's session manager is an in-process COM service.
    let manager: IAudioSessionManager2 =
        unsafe { device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)? };
    // SAFETY: manager is a valid Core Audio session manager.
    let sessions = unsafe { manager.GetSessionEnumerator()? };
    Ok((apartment, sessions))
}

fn find_roblox_session_volumes(
    sessions: &IAudioSessionEnumerator,
) -> Result<Vec<f32>, AudioBusError> {
    // SAFETY: sessions is a valid COM interface returned by GetSessionEnumerator.
    let count = unsafe { sessions.GetCount()? };
    let mut levels = Vec::new();
    for index in 0..count {
        // SAFETY: index is in the valid session range.
        let control = match unsafe { sessions.GetSession(index) } {
            Ok(control) => control,
            Err(_) => continue,
        };
        let control2: IAudioSessionControl2 = match control.cast() {
            Ok(control2) => control2,
            Err(_) => continue,
        };
        // SAFETY: GetProcessId is valid on IAudioSessionControl2.
        let process_id = match unsafe { control2.GetProcessId() } {
            Ok(process_id) => process_id,
            Err(_) => continue,
        };
        if !super::process::is_official_player_process_id(process_id) {
            continue;
        }
        let volume: ISimpleAudioVolume = match control2.cast() {
            Ok(volume) => volume,
            Err(_) => continue,
        };
        // SAFETY: the session has been identified as an official Roblox Player process session.
        let level = unsafe { volume.GetMasterVolume()? };
        levels.push(level.clamp(0.0, 1.0));
    }
    Ok(levels)
}

fn read_volume_on_worker() -> Result<u8, AudioBusError> {
    let (_apartment, sessions) = enumerate_roblox_sessions()?;
    let level = find_roblox_session_volumes(&sessions)?
        .first()
        .copied()
        .ok_or(AudioBusError::NoActiveRobloxSession)?;
    Ok(scalar_to_percent(level))
}

fn set_volume_on_worker(percent: u8) -> Result<usize, AudioBusError> {
    let (_apartment, sessions) = enumerate_roblox_sessions()?;
    // SAFETY: sessions is a valid COM interface returned by GetSessionEnumerator.
    let count = unsafe { sessions.GetCount()? };
    let level = percent_to_scalar(percent);
    let event_context = GUID::default();
    let mut updated = 0usize;

    for index in 0..count {
        // SAFETY: index is in the valid session range.
        let control = match unsafe { sessions.GetSession(index) } {
            Ok(control) => control,
            Err(_) => continue,
        };
        let control2: IAudioSessionControl2 = match control.cast() {
            Ok(control2) => control2,
            Err(_) => continue,
        };
        // SAFETY: GetProcessId is valid on IAudioSessionControl2.
        let process_id = match unsafe { control2.GetProcessId() } {
            Ok(process_id) => process_id,
            Err(_) => continue,
        };
        if !super::process::is_official_player_process_id(process_id) {
            continue;
        }
        let volume: ISimpleAudioVolume = match control2.cast() {
            Ok(volume) => volume,
            Err(_) => continue,
        };
        // SAFETY: this COM session was matched to the official Roblox Player executable.
        unsafe { volume.SetMasterVolume(level, &event_context)? };
        updated += 1;
    }

    if updated == 0 {
        Err(AudioBusError::NoActiveRobloxSession)
    } else {
        Ok(updated)
    }
}

fn percent_to_scalar(percent: u8) -> f32 {
    f32::from(percent.min(100)) / 100.0
}

fn scalar_to_percent(level: f32) -> u8 {
    (level.clamp(0.0, 1.0) * 100.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_percent_mapping_is_bounded_and_rounded() {
        assert_eq!(percent_to_scalar(0), 0.0);
        assert_eq!(percent_to_scalar(50), 0.5);
        assert_eq!(percent_to_scalar(100), 1.0);
        assert_eq!(scalar_to_percent(-1.0), 0);
        assert_eq!(scalar_to_percent(0.5), 50);
        assert_eq!(scalar_to_percent(1.0), 100);
        assert_eq!(scalar_to_percent(2.0), 100);
    }
}
