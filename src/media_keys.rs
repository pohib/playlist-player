//! Global Windows multimedia-key integration.
//!
//! The native message pump is isolated from Slint and audio threads. Hotkey
//! events are forwarded through a bounded channel and consumed on Slint's
//! event loop, where the existing playback callbacks remain the single source
//! of truth for queue and player state.

use std::sync::mpsc::{self, Receiver};
#[cfg(windows)]
use std::sync::mpsc::{SyncSender, TrySendError};

const MEDIA_COMMAND_QUEUE_CAPACITY: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCommand {
    TogglePlayback,
    Previous,
    Next,
}

pub fn start() -> Receiver<MediaCommand> {
    let (sender, receiver) = mpsc::sync_channel(MEDIA_COMMAND_QUEUE_CAPACITY);
    #[cfg(windows)]
    start_windows_listener(sender);
    #[cfg(not(windows))]
    drop(sender);
    receiver
}

#[cfg(windows)]
fn start_windows_listener(sender: SyncSender<MediaCommand>) {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT, VK_MEDIA_NEXT_TRACK,
            VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
        },
        WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY},
    };

    let spawn = std::thread::Builder::new()
        .name("playlist-player-media-keys".to_owned())
        .spawn(move || {
            let bindings = [
                (1, VK_MEDIA_PLAY_PAUSE, MediaCommand::TogglePlayback),
                (2, VK_MEDIA_PREV_TRACK, MediaCommand::Previous),
                (3, VK_MEDIA_NEXT_TRACK, MediaCommand::Next),
            ];
            let mut registered = Vec::new();
            for (id, key, _) in bindings {
                // A multimedia key may already be claimed by another application.
                // Keep the remaining keys active rather than failing the whole listener.
                if unsafe { RegisterHotKey(std::ptr::null_mut(), id, MOD_NOREPEAT, key as u32) }
                    != 0
                {
                    registered.push(id);
                } else {
                    tracing::debug!(hotkey = id, "Windows multimedia key is already registered");
                }
            }
            if registered.is_empty() {
                tracing::warn!("Windows did not grant any global multimedia-key registrations");
                return;
            }
            tracing::info!(
                registered = registered.len(),
                "Windows multimedia keys enabled"
            );

            let mut message: MSG = unsafe { std::mem::zeroed() };
            while unsafe { GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) } > 0 {
                if message.message != WM_HOTKEY {
                    continue;
                }
                let command = bindings
                    .iter()
                    .find(|(id, _, _)| *id as usize == message.wParam)
                    .map(|(_, _, command)| *command);
                if let Some(command) = command {
                    match sender.try_send(command) {
                        Ok(()) | Err(TrySendError::Full(_)) => {}
                        Err(TrySendError::Disconnected(_)) => break,
                    }
                }
            }
            for id in registered {
                unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
            }
        });
    if let Err(error) = spawn {
        tracing::warn!(%error, "could not start Windows multimedia-key listener");
    }
}

#[cfg(test)]
mod tests {
    use super::MediaCommand;

    #[test]
    fn media_commands_are_distinct_and_copyable() {
        let commands = [
            MediaCommand::TogglePlayback,
            MediaCommand::Previous,
            MediaCommand::Next,
        ];
        assert_ne!(commands[0], commands[1]);
        assert_ne!(commands[1], commands[2]);
        assert_eq!(commands[2], MediaCommand::Next);
    }
}
