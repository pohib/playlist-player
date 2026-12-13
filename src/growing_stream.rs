//! Growing, seekable disk spool for network-backed audio decoding.
//!
//! Network producers append bounded chunks to disk while Symphonia consumes
//! the same file through a blocking reader on its decoder thread. Temporary
//! lack of bytes waits on a condition variable; EOF is visible only after the
//! producer explicitly finishes. The audio callback never touches this type.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
};

struct SpoolState {
    file: Option<File>,
    written: u64,
    finished: bool,
    cancelled: bool,
    reader_interrupted: bool,
}

struct SharedSpool {
    state: Mutex<SpoolState>,
    changed: Condvar,
    path: PathBuf,
}

impl Drop for SharedSpool {
    fn drop(&mut self) {
        // Windows does not permit deleting an open file. Close the handle
        // before removing the spool; this runs only after every reader exits.
        if let Ok(state) = self.state.get_mut() {
            drop(state.file.take());
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

/// A single-writer growing file that can be read before the download completes.
#[derive(Clone)]
pub struct GrowingSpool {
    shared: Arc<SharedSpool>,
}

impl GrowingSpool {
    /// Create or truncate a private temporary spool file.
    pub fn create(path: &Path) -> io::Result<Self> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(path)?;
        Ok(Self {
            shared: Arc::new(SharedSpool {
                state: Mutex::new(SpoolState {
                    file: Some(file),
                    written: 0,
                    finished: false,
                    cancelled: false,
                    reader_interrupted: false,
                }),
                changed: Condvar::new(),
                path: path.to_path_buf(),
            }),
        })
    }

    /// Obtain a seekable reader for the decoder worker.
    pub fn reader(&self) -> GrowingReader {
        GrowingReader {
            shared: Arc::clone(&self.shared),
            cursor: 0,
        }
    }

    /// Interrupt a decoder read so its worker can process a pending seek.
    /// This does not cancel the network producer or discard buffered bytes.
    pub fn wake_reader(&self) -> io::Result<()> {
        let mut state = self.lock_state()?;
        state.reader_interrupted = true;
        self.shared.changed.notify_all();
        Ok(())
    }

    /// Append one network chunk and wake readers waiting at the growing edge.
    pub fn append(&self, bytes: &[u8]) -> io::Result<()> {
        if bytes.is_empty() {
            return Ok(());
        }
        let mut state = self.lock_state()?;
        if state.finished || state.cancelled {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "growing audio spool is already closed",
            ));
        }
        let offset = state.written;
        let file = state
            .file
            .as_mut()
            .ok_or_else(|| io::Error::other("growing audio spool file is closed"))?;
        file.seek(SeekFrom::Start(offset))?;
        file.write_all(bytes)?;
        state.written = offset.saturating_add(bytes.len() as u64);
        self.shared.changed.notify_all();
        Ok(())
    }

    /// Mark the producer's successful EOF. Readers drain remaining bytes then
    /// receive ordinary EOF.
    pub fn finish(&self) -> io::Result<()> {
        let mut state = self.lock_state()?;
        if !state.cancelled {
            state
                .file
                .as_mut()
                .ok_or_else(|| io::Error::other("growing audio spool file is closed"))?
                .flush()?;
            state.finished = true;
        }
        self.shared.changed.notify_all();
        Ok(())
    }

    /// Abort the producer and wake any decoder blocked waiting for more bytes.
    pub fn cancel(&self) -> io::Result<()> {
        let mut state = self.lock_state()?;
        state.cancelled = true;
        self.shared.changed.notify_all();
        Ok(())
    }

    pub fn bytes_written(&self) -> io::Result<u64> {
        Ok(self.lock_state()?.written)
    }

    pub fn is_finished(&self) -> io::Result<bool> {
        Ok(self.lock_state()?.finished)
    }

    fn lock_state(&self) -> io::Result<std::sync::MutexGuard<'_, SpoolState>> {
        self.shared
            .state
            .lock()
            .map_err(|_| io::Error::other("growing audio spool lock poisoned"))
    }
}

/// Independent cursor over a growing spool. Reads block only the caller's
/// decoder thread when it reaches bytes that have not arrived yet.
pub struct GrowingReader {
    shared: Arc<SharedSpool>,
    cursor: u64,
}

impl Read for GrowingReader {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() {
            return Ok(0);
        }

        let mut state = self
            .shared
            .state
            .lock()
            .map_err(|_| io::Error::other("growing audio spool lock poisoned"))?;

        while self.cursor >= state.written
            && !state.finished
            && !state.cancelled
            && !state.reader_interrupted
        {
            state = self
                .shared
                .changed
                .wait(state)
                .map_err(|_| io::Error::other("growing audio spool lock poisoned"))?;
        }

        if self.cursor >= state.written && state.reader_interrupted {
            state.reader_interrupted = false;
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "growing audio spool read was interrupted",
            ));
        }
        if state.cancelled {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "growing audio spool was cancelled",
            ));
        }
        if self.cursor >= state.written {
            return Ok(0);
        }

        let available = (state.written - self.cursor).min(output.len() as u64) as usize;
        let file = state
            .file
            .as_mut()
            .ok_or_else(|| io::Error::other("growing audio spool file is closed"))?;
        file.seek(SeekFrom::Start(self.cursor))?;
        let read = file.read(&mut output[..available])?;
        self.cursor = self.cursor.saturating_add(read as u64);
        Ok(read)
    }
}

impl Seek for GrowingReader {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let mut state = self
            .shared
            .state
            .lock()
            .map_err(|_| io::Error::other("growing audio spool lock poisoned"))?;
        // SeekFrom::End is defined relative to the final stream length.
        // A growing producer has no stable end until it finishes, so wait on
        // the producer condition variable rather than treating the current
        // downloaded prefix as EOF.
        if matches!(position, SeekFrom::End(_)) {
            while !state.finished && !state.cancelled {
                state = self
                    .shared
                    .changed
                    .wait(state)
                    .map_err(|_| io::Error::other("growing audio spool lock poisoned"))?;
            }
            if state.cancelled {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "growing audio spool was cancelled during end-relative seek",
                ));
            }
        }

        let target = match position {
            SeekFrom::Start(offset) => offset as i128,
            SeekFrom::Current(offset) => self.cursor as i128 + offset as i128,
            SeekFrom::End(offset) => state.written as i128 + offset as i128,
        };
        if target < 0 || target > u64::MAX as i128 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "audio seek position is outside the supported range",
            ));
        }

        // A provider producer writes independently of the decoder. Waiting at
        // this boundary lets forward seeks move beyond the currently buffered
        // prefix without restarting or cancelling the download. The producer
        // notifies this condition variable after every appended chunk.
        while target > state.written as i128 && !state.finished && !state.cancelled {
            state = self
                .shared
                .changed
                .wait(state)
                .map_err(|_| io::Error::other("growing audio spool lock poisoned"))?;
        }
        if state.cancelled {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "growing audio spool was cancelled during seek",
            ));
        }
        if target > state.written as i128 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "cannot seek beyond the completed audio stream",
            ));
        }

        self.cursor = target as u64;
        Ok(self.cursor)
    }
}

impl symphonia::core::io::MediaSource for GrowingReader {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        let state = self.shared.state.lock().ok()?;
        state.finished.then_some(state.written)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc, thread, time::Duration};

    #[test]
    fn reader_waits_for_appended_bytes_and_only_then_observes_eof() {
        let directory = tempfile::tempdir().unwrap();
        let spool = GrowingSpool::create(&directory.path().join("track.part")).unwrap();
        let mut reader = spool.reader();
        let producer = spool.clone();
        let (started_tx, started_rx) = mpsc::channel();

        let worker = thread::spawn(move || {
            started_tx.send(()).unwrap();
            thread::sleep(Duration::from_millis(20));
            producer.append(b"audio").unwrap();
            producer.finish().unwrap();
        });

        started_rx.recv().unwrap();
        let mut bytes = [0_u8; 8];
        assert_eq!(reader.read(&mut bytes).unwrap(), 5);
        assert_eq!(&bytes[..5], b"audio");
        assert_eq!(reader.read(&mut bytes).unwrap(), 0);
        worker.join().unwrap();
    }

    #[test]
    fn wake_does_not_interrupt_bytes_already_buffered_for_seek() {
        let directory = tempfile::tempdir().unwrap();
        let spool = GrowingSpool::create(&directory.path().join("buffered.part")).unwrap();
        spool.append(b"abc").unwrap();
        spool.wake_reader().unwrap();

        let mut reader = spool.reader();
        let mut buffered = [0_u8; 3];
        assert_eq!(reader.read(&mut buffered).unwrap(), 3);
        assert_eq!(&buffered, b"abc");
        assert_eq!(
            reader.read(&mut [0_u8; 1]).unwrap_err().kind(),
            io::ErrorKind::WouldBlock
        );

        spool.append(b"d").unwrap();
        assert_eq!(reader.read(&mut [0_u8; 1]).unwrap(), 1);
    }

    #[test]
    fn wake_reader_interrupts_a_blocked_read_without_cancelling_spool() {
        let directory = tempfile::tempdir().unwrap();
        let spool = GrowingSpool::create(&directory.path().join("track.part")).unwrap();
        let reader_spool = spool.clone();
        let mut reader = spool.reader();
        let worker = thread::spawn(move || reader.read(&mut [0_u8; 1]).unwrap_err().kind());

        thread::sleep(Duration::from_millis(20));
        reader_spool.wake_reader().unwrap();
        assert_eq!(worker.join().unwrap(), io::ErrorKind::WouldBlock);
        spool.append(b"audio").unwrap();
        let mut reader = spool.reader();
        let mut bytes = [0_u8; 5];
        assert_eq!(reader.read(&mut bytes).unwrap(), 5);
        assert_eq!(&bytes, b"audio");
    }

    #[test]
    fn reader_can_seek_within_downloaded_prefix() {
        let directory = tempfile::tempdir().unwrap();
        let spool = GrowingSpool::create(&directory.path().join("track.part")).unwrap();
        spool.append(b"012345").unwrap();
        let mut reader = spool.reader();
        let mut bytes = [0_u8; 3];
        assert_eq!(reader.read(&mut bytes).unwrap(), 3);
        assert_eq!(&bytes, b"012");
        assert_eq!(reader.seek(SeekFrom::Start(1)).unwrap(), 1);
        assert_eq!(reader.read(&mut bytes).unwrap(), 3);
        assert_eq!(&bytes, b"123");
        // An out-of-range seek is only knowable after the producer reports EOF.
        spool.finish().unwrap();
        assert_eq!(
            reader.seek(SeekFrom::Start(7)).unwrap_err().kind(),
            io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn end_relative_seek_waits_for_final_length_of_growing_stream() {
        let directory = tempfile::tempdir().unwrap();
        let spool = GrowingSpool::create(&directory.path().join("end-seek.part")).unwrap();
        spool.append(b"prefix").unwrap();

        let seek_spool = spool.clone();
        let (started_tx, started_rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut reader = seek_spool.reader();
            started_tx.send(()).unwrap();
            reader.seek(SeekFrom::End(-2)).unwrap()
        });

        started_rx.recv().unwrap();
        thread::sleep(Duration::from_millis(20));
        assert!(!worker.is_finished(), "end-relative seek must wait for EOF");
        spool.append(b"-tail").unwrap();
        spool.finish().unwrap();

        assert_eq!(worker.join().unwrap(), 9);
    }

    #[test]
    fn cancelled_end_relative_seek_is_interrupted() {
        let directory = tempfile::tempdir().unwrap();
        let spool = GrowingSpool::create(&directory.path().join("cancel-end-seek.part")).unwrap();
        spool.append(b"prefix").unwrap();

        let seek_spool = spool.clone();
        let (started_tx, started_rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut reader = seek_spool.reader();
            started_tx.send(()).unwrap();
            reader.seek(SeekFrom::End(0)).unwrap_err().kind()
        });

        started_rx.recv().unwrap();
        thread::sleep(Duration::from_millis(20));
        spool.cancel().unwrap();
        assert_eq!(worker.join().unwrap(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn forward_seek_waits_for_the_producer_to_append_the_requested_bytes() {
        let directory = tempfile::tempdir().unwrap();
        let spool = GrowingSpool::create(&directory.path().join("forward-seek.part")).unwrap();
        spool.append(b"012").unwrap();
        let reader = spool.reader();
        let (started_tx, started_rx) = mpsc::channel();
        let (seek_tx, seek_rx) = mpsc::channel();

        let worker = thread::spawn(move || {
            let mut reader = reader;
            started_tx.send(()).unwrap();
            let position = reader.seek(SeekFrom::Start(5)).unwrap();
            let mut bytes = [0_u8; 2];
            reader.read_exact(&mut bytes).unwrap();
            seek_tx.send((position, bytes)).unwrap();
        });

        started_rx.recv().unwrap();
        thread::sleep(Duration::from_millis(20));
        assert!(
            seek_rx.try_recv().is_err(),
            "forward seek must wait while the requested bytes are not available"
        );

        spool.append(b"34567").unwrap();
        assert_eq!(
            seek_rx.recv_timeout(Duration::from_secs(1)).unwrap(),
            (5, *b"56")
        );
        worker.join().unwrap();
    }

    #[test]
    fn forward_seek_past_completed_stream_returns_instead_of_waiting_forever() {
        let directory = tempfile::tempdir().unwrap();
        let spool = GrowingSpool::create(&directory.path().join("completed-seek.part")).unwrap();
        spool.append(b"audio").unwrap();
        spool.finish().unwrap();

        let mut reader = spool.reader();
        let error = reader.seek(SeekFrom::Start(6)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn cancellation_wakes_a_forward_seek_waiting_for_future_bytes() {
        let directory = tempfile::tempdir().unwrap();
        let spool = GrowingSpool::create(&directory.path().join("cancel-seek.part")).unwrap();
        spool.append(b"abc").unwrap();
        let reader = spool.reader();
        let (started_tx, started_rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut reader = reader;
            started_tx.send(()).unwrap();
            reader.seek(SeekFrom::Start(10)).unwrap_err().kind()
        });

        started_rx.recv().unwrap();
        thread::sleep(Duration::from_millis(20));
        spool.cancel().unwrap();
        assert_eq!(worker.join().unwrap(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn cancellation_wakes_reader_and_prevents_further_appends() {
        let directory = tempfile::tempdir().unwrap();
        let spool = GrowingSpool::create(&directory.path().join("track.part")).unwrap();
        let mut reader = spool.reader();
        spool.cancel().unwrap();
        assert_eq!(
            reader.read(&mut [0_u8; 1]).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        assert_eq!(
            spool.append(b"late").unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
    }

    #[test]
    fn spool_file_is_removed_after_last_reader_is_dropped() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("track.spool");
        let spool = GrowingSpool::create(&path).unwrap();
        let reader = spool.reader();
        spool.append(b"audio").unwrap();
        drop(spool);
        assert!(path.exists(), "reader still owns the backing file");
        drop(reader);
        assert!(
            !path.exists(),
            "last reader drop must release the temporary file"
        );
    }

    #[test]
    fn media_source_length_is_unknown_until_finish() {
        let directory = tempfile::tempdir().unwrap();
        let spool = GrowingSpool::create(&directory.path().join("track.part")).unwrap();
        let reader = spool.reader();
        assert_eq!(symphonia::core::io::MediaSource::byte_len(&reader), None);
        spool.append(b"abc").unwrap();
        spool.finish().unwrap();
        let reader = spool.reader();
        assert_eq!(symphonia::core::io::MediaSource::byte_len(&reader), Some(3));
    }
}
