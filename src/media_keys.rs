//! Global Windows multimedia-key integration.
//!
//! The native message pump is isolated from Slint and audio threads. Hotkey
//! events are forwarded through a bounded channel and consumed on Slint's
//! event loop, where the existing playback callbacks remain the single source
//! of truth. The listener is explicitly stopped when its owner is dropped.

#[cfg(windows)]
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{SyncSender, TrySendError},
    Arc,
};
use std::{
    sync::mpsc::{self, Receiver, TryRecvError},
    thread::JoinHandle,
};

const MEDIA_COMMAND_QUEUE_CAPACITY: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCommand {
    TogglePlayback,
    Previous,
    Next,
}

/// Owns the multimedia-key receiver and its platform listener lifecycle.
pub struct MediaKeyListener {
    receiver: Receiver<MediaCommand>,
    thread: Option<JoinHandle<()>>,
    #[cfg(windows)]
    shutdown: Arc<AtomicBool>,
}

impl MediaKeyListener {
    pub fn try_recv(&self) -> Result<MediaCommand, TryRecvError> {
        self.receiver.try_recv()
    }
}

impl Drop for MediaKeyListener {
    fn drop(&mut self) {
        #[cfg(windows)]
        self.shutdown.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            // The Windows listener polls its message queue at a short interval,
            // so shutdown is bounded and does not leave a process-lifetime thread.
            if thread.thread().id() != std::thread::current().id() {
                let _ = thread.join();
            }
        }
    }
}

pub fn start() -> MediaKeyListener {
    let (sender, receiver) = mpsc::sync_channel(MEDIA_COMMAND_QUEUE_CAPACITY);
    #[cfg(windows)]
    let (thread, shutdown) = {
        let shutdown = Arc::new(AtomicBool::new(false));
        (
            start_windows_listener(sender, Arc::clone(&shutdown)),
            shutdown,
        )
    };
    #[cfg(not(windows))]
    let thread = {
        drop(sender);
        None
    };
    MediaKeyListener {
        receiver,
        thread,
        #[cfg(windows)]
        shutdown,
    }
}

#[cfg(windows)]
fn start_windows_listener(
    sender: SyncSender<MediaCommand>,
    shutdown: Arc<AtomicBool>,
) -> Option<JoinHandle<()>> {
    use std::time::Duration;
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT, VK_MEDIA_NEXT_TRACK,
            VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
        },
        WindowsAndMessaging::{PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY},
    };

    std::thread::Builder::new()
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
            while !shutdown.load(Ordering::Acquire) {
                while unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) }
                    != 0
                {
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
                            Err(TrySendError::Disconnected(_)) => {
                                shutdown.store(true, Ordering::Release);
                                break;
                            }
                        }
                    }
                }
                if !shutdown.load(Ordering::Acquire) {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            for id in registered {
                unsafe { UnregisterHotKey(std::ptr::null_mut(), id) };
            }
            tracing::debug!("Windows multimedia-key listener stopped");
        })
        .map_err(|error| {
            tracing::warn!(%error, "could not start Windows multimedia-key listener");
            error
        })
        .ok()
}

#[cfg(test)]
mod tests {
    use super::{MediaCommand, MediaKeyListener};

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

    #[test]
    fn listener_exposes_non_blocking_receive() {
        let listener = MediaKeyListener {
            receiver: std::sync::mpsc::sync_channel(1).1,
            thread: None,
            #[cfg(windows)]
            shutdown: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        assert!(listener.try_recv().is_err());
    }
}
