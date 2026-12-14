//! HLS media-playlist downloader matching the Electron implementation.
//! Supports master playlists, MPEG-TS audio extraction and AES-128-CBC segments.

use aes::Aes128;
use anyhow::{bail, Context, Result};
use cbc::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use reqwest::blocking::Client;
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};
use uuid::Uuid;

use crate::growing_stream::GrowingSpool;

const MAX_HLS_AUDIO_BYTES: u64 = 512 * 1024 * 1024;
const MAX_HLS_SEGMENT_BYTES: usize = 32 * 1024 * 1024;
const MAX_HLS_PLAYLIST_BYTES: usize = 1024 * 1024;
const MAX_HLS_KEY_BYTES: usize = 16;

type Aes128CbcDec = cbc::Decryptor<Aes128>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    pub url: String,
    pub sequence: u64,
    pub key: Option<EncryptionKey>,
    /// Optional byte range within the segment URL (HLS EXT-X-BYTERANGE).
    pub byte_range: Option<ByteRange>,
    /// Start offset on the media timeline.
    pub start: Duration,
    /// Duration declared by EXTINF.
    pub duration: Duration,
    /// The segment begins a new transport-stream continuity epoch.
    pub discontinuity: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncryptionKey {
    pub url: String,
    pub iv: Option<[u8; 16]>,
}

/// A media segment stored as a byte range inside a larger resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteRange {
    pub offset: u64,
    pub length: u64,
}

fn parse_byte_range(value: &str) -> Result<(u64, Option<u64>)> {
    let (length, offset) = value
        .trim()
        .split_once('@')
        .map_or((value.trim(), None), |(length, offset)| {
            (length, Some(offset))
        });
    let length = length
        .parse::<u64>()
        .context("invalid HLS byte-range length")?;
    if length == 0 {
        bail!("HLS byte-range length must be greater than zero");
    }
    let offset = offset
        .map(str::parse::<u64>)
        .transpose()
        .context("invalid HLS byte-range offset")?;
    Ok((length, offset))
}

#[derive(Clone, Debug, PartialEq)]
pub struct MediaPlaylist {
    pub segments: Vec<Segment>,
    pub duration_seconds: f64,
}

/// Stable description of an HLS timeline seek. The producer starts at
/// `segment_index`, resets transport/decryption state, and discards the
/// `segment_offset` prefix from that segment before feeding the decoder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HlsSeekPlan {
    pub segment_index: usize,
    pub segment_offset: Duration,
    pub segment_start: Duration,
}

impl MediaPlaylist {
    /// Resolve a media time to its segment and offset within that segment.
    /// The end of one segment belongs to the next segment, avoiding a seek
    /// landing on a completed boundary.
    pub fn segment_at_time(&self, position: Duration) -> Option<(usize, Duration)> {
        self.segments
            .iter()
            .enumerate()
            .find_map(|(index, segment)| {
                let end = segment.start.checked_add(segment.duration)?;
                (position >= segment.start && position < end)
                    .then_some((index, position.saturating_sub(segment.start)))
            })
    }

    /// Build the producer-side plan needed to restart HLS at a media time.
    /// Positions in playlist gaps or at/after the end are rejected rather than
    /// silently snapping to unrelated media.
    pub fn seek_plan(&self, position: Duration) -> Option<HlsSeekPlan> {
        let (segment_index, segment_offset) = self.segment_at_time(position)?;
        let segment = self.segments.get(segment_index)?;
        Some(HlsSeekPlan {
            segment_index,
            segment_offset,
            segment_start: segment.start,
        })
    }
}

fn parse_attributes(input: &str) -> HashMap<String, String> {
    let mut result = HashMap::new();
    let mut chars = input.char_indices().peekable();
    while let Some((start, _)) = chars.next() {
        let rest = &input[start..];
        let Some(eq) = rest.find('=') else { continue };
        let key = rest[..eq].trim().trim_matches(',');
        let value_start = start + eq + 1;
        if key.is_empty() {
            continue;
        }
        let value = if input[value_start..].starts_with('"') {
            let begin = value_start + 1;
            match input[begin..].find('"') {
                Some(end) => input[begin..begin + end].to_owned(),
                None => input[begin..].to_owned(),
            }
        } else {
            input[value_start..]
                .split(',')
                .next()
                .unwrap_or("")
                .trim()
                .to_owned()
        };
        result.insert(key.to_owned(), value);
        while let Some((idx, ch)) = chars.peek().copied() {
            if idx < value_start || ch != ',' {
                chars.next();
            } else {
                chars.next();
                break;
            }
        }
    }
    result
}

fn resolve(base: &str, value: &str) -> Result<String> {
    Ok(url::Url::parse(base)?.join(value)?.to_string())
}

pub fn parse_media_playlist(text: &str, base_url: &str) -> Result<MediaPlaylist> {
    let mut sequence = 0_u64;
    let mut segments = Vec::new();
    let mut duration_seconds = 0.0;
    let mut next_duration = Duration::ZERO;
    let mut timeline_position = Duration::ZERO;
    let mut current_key: Option<EncryptionKey> = None;
    let mut next_discontinuity = false;
    let mut next_byte_range: Option<(u64, Option<u64>)> = None;
    let mut previous_range_ends: HashMap<String, u64> = HashMap::new();

    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if let Some(value) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            sequence = value.trim().parse().context("invalid HLS media sequence")?;
        } else if let Some(value) = line.strip_prefix("#EXT-X-KEY:") {
            let attrs = parse_attributes(value);
            let method = attrs.get("METHOD").map(String::as_str).unwrap_or("NONE");
            if method == "NONE" {
                current_key = None;
            } else if method == "AES-128" {
                let uri = attrs.get("URI").context("HLS AES-128 key URI is missing")?;
                let iv = attrs.get("IV").map(|value| parse_iv(value)).transpose()?;
                current_key = Some(EncryptionKey {
                    url: resolve(base_url, uri)?,
                    iv,
                });
            } else {
                bail!("Unsupported HLS encryption method: {method}");
            }
        } else if line == "#EXT-X-DISCONTINUITY" {
            next_discontinuity = true;
        } else if let Some(value) = line.strip_prefix("#EXT-X-BYTERANGE:") {
            next_byte_range = Some(parse_byte_range(value)?);
        } else if let Some(value) = line.strip_prefix("#EXTINF:") {
            let number = value.split(',').next().unwrap_or("").trim();
            let seconds = number
                .parse::<f64>()
                .context("invalid HLS EXTINF duration")?;
            if !seconds.is_finite() || seconds < 0.0 {
                bail!("HLS EXTINF duration must be finite and non-negative");
            }
            next_duration = Duration::try_from_secs_f64(seconds)
                .context("HLS EXTINF duration is out of range")?;
            duration_seconds += seconds;
        } else if !line.starts_with('#') {
            let segment_url = resolve(base_url, line)?;
            let byte_range = if let Some((length, explicit_offset)) = next_byte_range.take() {
                let offset = explicit_offset
                    .or_else(|| previous_range_ends.get(&segment_url).copied())
                    .context(
                        "implicit HLS byte-range offset has no preceding range for this resource",
                    )?;
                let end = offset
                    .checked_add(length)
                    .context("HLS byte-range end overflow")?;
                previous_range_ends.insert(segment_url.clone(), end);
                Some(ByteRange { offset, length })
            } else {
                None
            };
            segments.push(Segment {
                url: segment_url,
                sequence,
                key: current_key.clone(),
                byte_range,
                start: timeline_position,
                duration: next_duration,
                discontinuity: std::mem::take(&mut next_discontinuity),
            });
            timeline_position = timeline_position.saturating_add(next_duration);
            next_duration = Duration::ZERO;
            sequence = sequence.saturating_add(1);
        }
    }
    Ok(MediaPlaylist {
        segments,
        duration_seconds,
    })
}

fn parse_iv(value: &str) -> Result<[u8; 16]> {
    let hex = value
        .trim()
        .strip_prefix("0x")
        .or_else(|| value.trim().strip_prefix("0X"))
        .unwrap_or(value.trim());
    if hex.len() > 32 || hex.is_empty() {
        bail!("Invalid HLS AES IV");
    }
    let padded = format!("{:0>32}", hex);
    let mut iv = [0_u8; 16];
    let (pairs, _) = padded.as_bytes().as_chunks::<2>();
    for (i, chunk) in pairs.iter().enumerate() {
        iv[i] = u8::from_str_radix(std::str::from_utf8(chunk)?, 16)?;
    }
    Ok(iv)
}

fn read_limited<R: Read>(reader: R, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .context("Unable to read bounded response")?;
    if bytes.len() > limit {
        bail!("HLS resource exceeds its {limit}-byte safety limit");
    }
    Ok(bytes)
}

/// Read a bounded HLS resource. Checking Content-Length alone is insufficient:
/// chunked responses can omit it, so the reader is also capped at limit + 1.
fn get_bytes(
    client: &Client,
    url: &str,
    headers: &HashMap<String, String>,
    limit: usize,
) -> Result<Vec<u8>> {
    get_bytes_with_range(client, url, headers, limit, None)
}

const HLS_REQUEST_ATTEMPTS: usize = 4;

fn retryable_http_status(status: reqwest::StatusCode) -> bool {
    status == reqwest::StatusCode::REQUEST_TIMEOUT
        || status == reqwest::StatusCode::TOO_MANY_REQUESTS
        || status.is_server_error()
}

fn retry_delay(attempt: usize) -> Duration {
    Duration::from_millis(150_u64.saturating_mul(1_u64 << attempt.min(3)))
}

fn wait_before_retry(delay: Duration, cancelled: Option<&AtomicBool>) -> Result<()> {
    let slice = Duration::from_millis(50);
    let mut remaining = delay;
    while !remaining.is_zero() {
        if cancelled.is_some_and(|flag| flag.load(Ordering::Acquire)) {
            bail!("Загрузка отменена");
        }
        let wait = remaining.min(slice);
        thread::sleep(wait);
        remaining = remaining.saturating_sub(wait);
    }
    Ok(())
}

fn send_hls_request_once(
    client: &Client,
    url: &str,
    headers: &HashMap<String, String>,
    byte_range: Option<ByteRange>,
    cancelled: Option<&AtomicBool>,
) -> Result<reqwest::blocking::Response> {
    if cancelled.is_some_and(|flag| flag.load(Ordering::Acquire)) {
        bail!("Загрузка отменена");
    }
    let mut request = client.get(url);
    for (name, value) in headers {
        request = request.header(name, value);
    }
    if let Some(range) = byte_range {
        let end = range
            .offset
            .checked_add(range.length - 1)
            .context("HLS byte-range end overflow")?;
        request = request.header(
            reqwest::header::RANGE,
            format!("bytes={}-{}", range.offset, end),
        );
    }
    request
        .send()
        .with_context(|| format!("HLS request failed: {url}"))
}

fn get_bytes_with_range(
    client: &Client,
    url: &str,
    headers: &HashMap<String, String>,
    limit: usize,
    byte_range: Option<ByteRange>,
) -> Result<Vec<u8>> {
    get_bytes_with_range_cancellable(client, url, headers, limit, byte_range, None)
}

fn get_bytes_with_range_cancellable(
    client: &Client,
    url: &str,
    headers: &HashMap<String, String>,
    limit: usize,
    byte_range: Option<ByteRange>,
    cancelled: Option<&AtomicBool>,
) -> Result<Vec<u8>> {
    for attempt in 0..HLS_REQUEST_ATTEMPTS {
        if cancelled.is_some_and(|flag| flag.load(Ordering::Acquire)) {
            bail!("Загрузка отменена");
        }
        let response = match send_hls_request_once(client, url, headers, byte_range, cancelled) {
            Ok(response) if retryable_http_status(response.status()) => {
                if attempt + 1 == HLS_REQUEST_ATTEMPTS {
                    bail!(
                        "HLS HTTP {} after {} attempts",
                        response.status(),
                        HLS_REQUEST_ATTEMPTS
                    );
                }
                drop(response);
                wait_before_retry(retry_delay(attempt), cancelled)?;
                continue;
            }
            Ok(response) => response,
            Err(error) if attempt + 1 < HLS_REQUEST_ATTEMPTS => {
                wait_before_retry(retry_delay(attempt), cancelled)?;
                tracing::debug!(%error, attempt = attempt + 1, "retrying HLS request");
                continue;
            }
            Err(error) => return Err(error),
        };

        if let Some(range) = byte_range {
            if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
                bail!(
                    "HLS byte-range request returned HTTP {}; expected 206 Partial Content",
                    response.status()
                );
            }
            let end = range
                .offset
                .checked_add(range.length - 1)
                .context("HLS byte-range end overflow")?;
            let expected_prefix = format!("bytes {}-{}/", range.offset, end);
            let content_range = response
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default();
            if !content_range.starts_with(&expected_prefix) {
                bail!("HLS byte-range response has an unexpected Content-Range: {content_range}");
            }
        } else if !response.status().is_success() {
            bail!("HLS HTTP {}", response.status());
        }
        if response
            .content_length()
            .is_some_and(|length| length > limit as u64)
        {
            bail!("HLS resource exceeds its {limit}-byte safety limit");
        }

        match read_limited(response, limit) {
            Ok(bytes) => {
                if let Some(range) = byte_range {
                    if bytes.len() as u64 != range.length {
                        bail!(
                            "HLS byte-range response length mismatch: expected {}, received {}",
                            range.length,
                            bytes.len()
                        );
                    }
                }
                return Ok(bytes);
            }
            Err(error)
                if attempt + 1 < HLS_REQUEST_ATTEMPTS
                    && !error.to_string().contains("exceeds its") =>
            {
                tracing::debug!(%error, attempt = attempt + 1, "retrying interrupted HLS response body");
                wait_before_retry(retry_delay(attempt), cancelled)?;
            }
            Err(error) => return Err(error),
        }
    }
    bail!("HLS request exhausted retry attempts: {url}")
}

fn load_media(
    client: &Client,
    mut url: String,
    headers: &HashMap<String, String>,
) -> Result<MediaPlaylist> {
    let text = String::from_utf8(get_bytes(client, &url, headers, MAX_HLS_PLAYLIST_BYTES)?)?;
    if text.contains("#EXT-X-STREAM-INF") {
        let lines = text.lines().map(str::trim).collect::<Vec<_>>();
        let mut best: Option<(u64, String)> = None;
        for (index, line) in lines.iter().enumerate() {
            if let Some(attrs) = line.strip_prefix("#EXT-X-STREAM-INF:") {
                let bandwidth = parse_attributes(attrs)
                    .get("BANDWIDTH")
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(0);
                if let Some(next) = lines
                    .iter()
                    .skip(index + 1)
                    .find(|v| !v.is_empty() && !v.starts_with('#'))
                {
                    if best
                        .as_ref()
                        .is_none_or(|(current, _)| bandwidth > *current)
                    {
                        best = Some((bandwidth, resolve(&url, next)?));
                    }
                }
            }
        }
        url = best
            .context("HLS master playlist contains no media variants")?
            .1;
        let media = String::from_utf8(get_bytes(client, &url, headers, MAX_HLS_PLAYLIST_BYTES)?)?;
        parse_media_playlist(&media, &url)
    } else {
        parse_media_playlist(&text, &url)
    }
}

fn decrypt_segment(data: Vec<u8>, key: &[u8], iv: [u8; 16]) -> Result<Vec<u8>> {
    if key.len() != 16 || data.is_empty() || !data.len().is_multiple_of(16) {
        bail!("Invalid AES-128 HLS key or encrypted segment length");
    }
    let decryptor = Aes128CbcDec::new_from_slices(key, &iv)
        .map_err(|_| anyhow::anyhow!("Invalid AES-128 key"))?;
    decryptor
        .decrypt_padded_vec_mut::<Pkcs7>(&data)
        .map_err(|_| anyhow::anyhow!("Unable to decrypt HLS segment (AES-128 padding error)"))
}

fn sequence_iv(sequence: u64) -> [u8; 16] {
    let mut iv = [0_u8; 16];
    iv[8..].copy_from_slice(&sequence.to_be_bytes());
    iv
}

/// Extract AAC/MP3 PES payloads from MPEG-TS packets, preserving segment order.
#[derive(Default)]
pub struct TsAudioDemuxer {
    pmt_pid: Option<u16>,
    audio_pid: Option<u16>,
    audio_stream_type: u8,
    started: bool,
    /// Incomplete MPEG-TS packet bytes carried across arbitrary network reads
    /// and segment boundaries (at most 187 bytes after each push).
    packet_remainder: Vec<u8>,
    output: Vec<u8>,
}

impl TsAudioDemuxer {
    pub fn push(&mut self, data: &[u8]) {
        self.packet_remainder.extend_from_slice(data);
        let mut offset = 0;
        while offset + 188 <= self.packet_remainder.len() {
            if self.packet_remainder[offset] != 0x47 {
                let search_end = self.packet_remainder.len().saturating_sub(187);
                if let Some(next) = self.packet_remainder[offset + 1..search_end]
                    .iter()
                    .position(|byte| *byte == 0x47)
                {
                    offset += next + 1;
                    continue;
                }
                // Keep only bytes that could still form a packet once the next
                // network read arrives; never let malformed input grow the carry.
                offset = self.packet_remainder.len().saturating_sub(187);
                break;
            }
            let packet = &self.packet_remainder[offset..offset + 188];
            offset += 188;
            let pid = (((packet[1] & 0x1f) as u16) << 8) | packet[2] as u16;
            let payload_start_indicator = packet[1] & 0x40 != 0;
            let adaptation = (packet[3] >> 4) & 0x03;
            if adaptation & 1 == 0 {
                continue;
            }
            let mut payload_offset = 4;
            if adaptation & 2 != 0 {
                payload_offset += 1 + packet[4] as usize;
            }
            if payload_offset >= 188 {
                continue;
            }
            let payload = &packet[payload_offset..];

            if pid == 0 && payload_start_indicator && self.pmt_pid.is_none() {
                if payload.is_empty() {
                    continue;
                }
                let start = 1 + payload[0] as usize;
                if payload.len() >= start + 12 {
                    self.pmt_pid = Some(
                        (((payload[start + 10] & 0x1f) as u16) << 8) | payload[start + 11] as u16,
                    );
                }
            } else if Some(pid) == self.pmt_pid
                && payload_start_indicator
                && self.audio_pid.is_none()
            {
                if payload.is_empty() {
                    continue;
                }
                let start = 1 + payload[0] as usize;
                if payload.len() < start + 12 {
                    continue;
                }
                let section = &payload[start..];
                let section_length = (((section[1] & 0x0f) as usize) << 8) | section[2] as usize;
                let program_info_length =
                    (((section[10] & 0x0f) as usize) << 8) | section[11] as usize;
                let mut pos = 12 + program_info_length;
                let end = (3 + section_length).saturating_sub(4).min(section.len());
                while pos + 5 <= end {
                    let stream_type = section[pos];
                    let elementary_pid =
                        (((section[pos + 1] & 0x1f) as u16) << 8) | section[pos + 2] as u16;
                    let info_length =
                        (((section[pos + 3] & 0x0f) as usize) << 8) | section[pos + 4] as usize;
                    if matches!(stream_type, 0x0f | 0x03 | 0x04) {
                        self.audio_pid = Some(elementary_pid);
                        self.audio_stream_type = stream_type;
                        break;
                    }
                    pos += 5 + info_length;
                }
            } else if Some(pid) == self.audio_pid {
                if payload_start_indicator {
                    if payload.len() >= 9 && payload[..3] == [0, 0, 1] {
                        let header_len = payload[8] as usize;
                        let start = 9 + header_len;
                        self.started = start <= payload.len();
                        if self.started {
                            self.output.extend_from_slice(&payload[start..]);
                        }
                    } else {
                        self.started = false;
                    }
                } else if self.started {
                    self.output.extend_from_slice(payload);
                }
            }
        }
        if offset > 0 {
            self.packet_remainder.drain(..offset);
        }
    }

    /// Reset transport discovery at an HLS discontinuity while preserving
    /// already-extracted audio and the accumulated output stream.
    fn reset_transport_epoch(&mut self) {
        self.pmt_pid = None;
        self.audio_pid = None;
        self.audio_stream_type = 0;
        self.started = false;
        self.packet_remainder.clear();
    }

    /// Reset every parser and output buffer when the HLS producer restarts at
    /// a new timeline position. Unlike a discontinuity, a seek must not retain
    /// audio extracted from the previous position.
    pub fn reset_for_seek(&mut self) {
        self.reset_transport_epoch();
        self.output.clear();
    }

    /// Move already-demuxed audio out of the parser so long playlists do not
    /// retain the complete decoded stream in RAM.
    pub fn drain_output(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.output)
    }

    fn extension(&self) -> &'static str {
        if self.audio_stream_type == 0x0f {
            "aac"
        } else {
            "mp3"
        }
    }

    pub fn finish_streamed(self, total_audio_bytes: u64) -> Result<&'static str> {
        if total_audio_bytes < 1024 {
            bail!("HLS stream did not contain extractable audio");
        }
        Ok(self.extension())
    }

    pub fn finish(self) -> Result<(Vec<u8>, &'static str)> {
        if self.output.len() < 1024 {
            bail!("HLS stream did not contain extractable audio");
        }
        let extension = self.extension();
        Ok((self.output, extension))
    }
}

/// Download/decrypt HLS segments and write the extracted elementary stream.
pub fn download_hls(
    client: &Client,
    url: &str,
    headers: &HashMap<String, String>,
    destination_without_extension: &Path,
    cancelled: &AtomicBool,
) -> Result<std::path::PathBuf> {
    download_hls_with_progress(
        client,
        url,
        headers,
        destination_without_extension,
        cancelled,
        |_| {},
    )
}

pub fn download_hls_with_progress<Progress>(
    client: &Client,
    url: &str,
    headers: &HashMap<String, String>,
    destination_without_extension: &Path,
    cancelled: &AtomicBool,
    progress: Progress,
) -> Result<std::path::PathBuf>
where
    Progress: FnMut(u64),
{
    download_hls_internal(
        client,
        url,
        headers,
        destination_without_extension,
        cancelled,
        progress,
        None,
    )
}

/// Download and demux HLS segments incrementally into both the offline file
/// and a growing seekable spool consumed by the background audio decoder.
pub fn download_hls_streaming_with_progress<Progress>(
    client: &Client,
    url: &str,
    headers: &HashMap<String, String>,
    destination_without_extension: &Path,
    cancelled: &AtomicBool,
    spool: &GrowingSpool,
    progress: Progress,
) -> Result<std::path::PathBuf>
where
    Progress: FnMut(u64),
{
    download_hls_internal(
        client,
        url,
        headers,
        destination_without_extension,
        cancelled,
        progress,
        Some(spool),
    )
}

fn download_hls_internal<Progress>(
    client: &Client,
    url: &str,
    headers: &HashMap<String, String>,
    destination_without_extension: &Path,
    cancelled: &AtomicBool,
    mut progress: Progress,
    spool: Option<&GrowingSpool>,
) -> Result<std::path::PathBuf>
where
    Progress: FnMut(u64),
{
    let playlist = load_media(client, url.to_owned(), headers)?;
    if playlist.segments.is_empty() {
        bail!("HLS playlist contains no media segments");
    }
    let destination_parent = destination_without_extension
        .parent()
        .context("HLS destination has no parent directory")?;
    fs::create_dir_all(destination_parent)?;
    // Write each demuxed segment immediately. Memory use is bounded by the
    // current encrypted TS segment plus the small parser carry-over buffer.
    let file_name = destination_without_extension
        .file_name()
        .context("HLS destination has no file name")?
        .to_string_lossy();
    // A unique sibling temp file prevents concurrent track requests from
    // truncating or deleting one another's in-progress HLS output.
    let temporary = destination_parent.join(format!(".{file_name}.{}.hls.part", Uuid::new_v4()));
    let result = (|| -> Result<std::path::PathBuf> {
        let mut output = File::create(&temporary)?;
        let mut key_cache: HashMap<String, Vec<u8>> = HashMap::new();
        let mut demuxer = TsAudioDemuxer::default();
        let mut total_audio_bytes = 0_u64;
        let mut total_network_bytes = 0_u64;

        for segment in &playlist.segments {
            if cancelled.load(Ordering::Acquire) {
                bail!("Загрузка отменена");
            }
            if segment.discontinuity {
                demuxer.reset_transport_epoch();
            }
            let mut bytes = get_bytes_with_range_cancellable(
                client,
                &segment.url,
                headers,
                MAX_HLS_SEGMENT_BYTES,
                segment.byte_range,
                Some(cancelled),
            )?;
            total_network_bytes = total_network_bytes.saturating_add(bytes.len() as u64);
            if bytes.len() > MAX_HLS_SEGMENT_BYTES {
                bail!("HLS segment exceeds the 32 MiB safety limit");
            }
            if let Some(key_ref) = &segment.key {
                if !key_cache.contains_key(&key_ref.url) {
                    let key = get_bytes_with_range_cancellable(
                        client,
                        &key_ref.url,
                        headers,
                        MAX_HLS_KEY_BYTES,
                        None,
                        Some(cancelled),
                    )?;
                    if key.len() != 16 {
                        bail!("HLS AES-128 key must contain exactly 16 bytes");
                    }
                    key_cache.insert(key_ref.url.clone(), key);
                }
                let key = key_cache.get(&key_ref.url).expect("key inserted above");
                bytes = decrypt_segment(
                    bytes,
                    key,
                    key_ref.iv.unwrap_or_else(|| sequence_iv(segment.sequence)),
                )?;
            }
            demuxer.push(&bytes);
            let audio = demuxer.drain_output();
            total_audio_bytes = total_audio_bytes.saturating_add(audio.len() as u64);
            if total_audio_bytes > MAX_HLS_AUDIO_BYTES {
                bail!("HLS audio exceeds the 512 MiB safety limit");
            }
            output.write_all(&audio)?;
            if let Some(spool) = spool {
                spool
                    .append(&audio)
                    .context("Не удалось передать HLS-аудио декодеру")?;
            }
            // Report actual media-segment payload received, not extracted audio size.
            progress(total_network_bytes);
        }

        let extension = demuxer.finish_streamed(total_audio_bytes)?;
        if let Some(spool) = spool {
            spool.finish()?;
        }
        output.flush()?;
        output.sync_all()?;
        drop(output);

        if cancelled.load(Ordering::Acquire) {
            bail!("Загрузка отменена");
        }
        let destination = destination_without_extension.with_extension(extension);
        replace_hls_file(&temporary, &destination)?;
        Ok(destination)
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temporary);
        if let Some(spool) = spool {
            let _ = spool.cancel();
        }
    }
    result
}

fn replace_hls_file(temporary: &Path, destination: &Path) -> Result<()> {
    if !destination.exists() {
        return fs::rename(temporary, destination)
            .with_context(|| format!("Не удалось сохранить HLS-кэш {}", destination.display()));
    }
    let backup = destination.with_file_name(format!(
        ".{}.{}.previous",
        destination
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("audio"),
        Uuid::new_v4()
    ));
    fs::rename(destination, &backup).with_context(|| {
        format!(
            "Не удалось подготовить замену HLS-кэша {}",
            destination.display()
        )
    })?;
    match fs::rename(temporary, destination) {
        Ok(()) => {
            if let Err(error) = fs::remove_file(&backup) {
                tracing::warn!(%error, path = %backup.display(), "could not remove replaced HLS cache backup");
            }
            Ok(())
        }
        Err(error) => {
            if let Err(restore_error) = fs::rename(&backup, destination) {
                return Err(error).with_context(|| {
                    format!("Не удалось сохранить HLS-кэш {} и восстановить прежнюю копию ({restore_error})", destination.display())
                });
            }
            Err(error)
                .with_context(|| format!("Не удалось сохранить HLS-кэш {}", destination.display()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_explicit_and_implicit_byte_ranges_for_the_same_resource() {
        let playlist = parse_media_playlist(
            "#EXTM3U\n#EXT-X-BYTERANGE:100@0\n#EXTINF:2,\nmedia.ts\n#EXT-X-BYTERANGE:80\n#EXTINF:2,\nmedia.ts\n#EXT-X-BYTERANGE:20@500\n#EXTINF:2,\nother.ts",
            "https://cdn.example/path/list.m3u8",
        ).unwrap();
        assert_eq!(
            playlist.segments[0].byte_range,
            Some(ByteRange {
                offset: 0,
                length: 100
            })
        );
        assert_eq!(
            playlist.segments[1].byte_range,
            Some(ByteRange {
                offset: 100,
                length: 80
            })
        );
        assert_eq!(
            playlist.segments[2].byte_range,
            Some(ByteRange {
                offset: 500,
                length: 20
            })
        );
    }

    #[test]
    fn rejects_invalid_or_unresolvable_byte_ranges() {
        assert!(parse_media_playlist(
            "#EXT-X-BYTERANGE:0@0\nsegment.ts",
            "https://cdn.example/list.m3u8",
        )
        .is_err());
        assert!(parse_media_playlist(
            "#EXT-X-BYTERANGE:100\nsegment.ts",
            "https://cdn.example/list.m3u8",
        )
        .is_err());
        assert!(parse_media_playlist(
            "#EXT-X-BYTERANGE:18446744073709551615@1\nsegment.ts",
            "https://cdn.example/list.m3u8",
        )
        .is_err());
    }

    #[test]
    fn media_timeline_resolves_segment_and_offset_at_boundaries() {
        let playlist = parse_media_playlist(
            "#EXTM3U\n#EXTINF:2.5,\none.ts\n#EXTINF:3,\ntwo.ts\n#EXTINF:1.25,\nthree.ts",
            "https://cdn.example/list.m3u8",
        )
        .unwrap();

        assert_eq!(
            playlist.segment_at_time(Duration::from_millis(2_499)),
            Some((0, Duration::from_millis(2_499)))
        );
        assert_eq!(
            playlist.segment_at_time(Duration::from_millis(2_500)),
            Some((1, Duration::ZERO))
        );
        assert_eq!(
            playlist.segment_at_time(Duration::from_millis(4_000)),
            Some((1, Duration::from_millis(1_500)))
        );
        assert_eq!(playlist.segment_at_time(Duration::from_millis(6_750)), None);
    }

    #[test]
    fn hls_seek_plan_identifies_segment_and_intra_segment_offset() {
        let playlist = parse_media_playlist(
            "#EXTM3U\n#EXTINF:2.5,\none.ts\n#EXTINF:3,\ntwo.ts\n#EXTINF:1.25,\nthree.ts",
            "https://cdn.example/list.m3u8",
        )
        .unwrap();

        assert_eq!(
            playlist.seek_plan(Duration::from_millis(4_000)),
            Some(HlsSeekPlan {
                segment_index: 1,
                segment_offset: Duration::from_millis(1_500),
                segment_start: Duration::from_millis(2_500),
            })
        );
        assert_eq!(playlist.seek_plan(Duration::ZERO).unwrap().segment_index, 0);
        assert_eq!(playlist.seek_plan(Duration::from_millis(6_750)), None);
    }

    #[test]
    fn discontinuity_resets_transport_state_but_preserves_extracted_audio() {
        let mut demuxer = TsAudioDemuxer::default();
        demuxer
            .output
            .extend_from_slice(b"audio-before-discontinuity");
        demuxer.pmt_pid = Some(100);
        demuxer.audio_pid = Some(200);
        demuxer.audio_stream_type = 0x0f;
        demuxer.started = true;
        demuxer.packet_remainder.extend_from_slice(&[0x47, 0x00]);

        demuxer.reset_transport_epoch();

        assert_eq!(demuxer.output, b"audio-before-discontinuity");
        assert_eq!(demuxer.pmt_pid, None);
        assert_eq!(demuxer.audio_pid, None);
        assert_eq!(demuxer.audio_stream_type, 0);
        assert!(!demuxer.started);
        assert!(demuxer.packet_remainder.is_empty());
    }

    #[test]
    fn seek_reset_discards_old_audio_and_transport_state() {
        let mut demuxer = TsAudioDemuxer::default();
        demuxer.output.extend_from_slice(b"old-position-audio");
        demuxer.pmt_pid = Some(100);
        demuxer.audio_pid = Some(200);
        demuxer.audio_stream_type = 0x0f;
        demuxer.started = true;
        demuxer.packet_remainder.extend_from_slice(&[0x47, 0x00]);

        demuxer.reset_for_seek();

        assert!(demuxer.output.is_empty());
        assert_eq!(demuxer.pmt_pid, None);
        assert_eq!(demuxer.audio_pid, None);
        assert_eq!(demuxer.audio_stream_type, 0);
        assert!(!demuxer.started);
        assert!(demuxer.packet_remainder.is_empty());
    }

    #[test]
    fn hls_seek_plan_rejects_timeline_gaps_instead_of_snapping_to_next_segment() {
        let playlist = MediaPlaylist {
            segments: vec![
                Segment {
                    url: "https://cdn.example/one.ts".into(),
                    sequence: 1,
                    key: None,
                    byte_range: None,
                    start: Duration::ZERO,
                    duration: Duration::from_secs(2),
                    discontinuity: false,
                },
                Segment {
                    url: "https://cdn.example/two.ts".into(),
                    sequence: 2,
                    key: None,
                    byte_range: None,
                    start: Duration::from_secs(5),
                    duration: Duration::from_secs(2),
                    discontinuity: true,
                },
            ],
            duration_seconds: 7.0,
        };

        assert_eq!(playlist.seek_plan(Duration::from_secs(3)), None);
        assert_eq!(
            playlist.seek_plan(Duration::from_secs(5)),
            Some(HlsSeekPlan {
                segment_index: 1,
                segment_offset: Duration::ZERO,
                segment_start: Duration::from_secs(5),
            })
        );
    }

    #[test]
    fn hls_seek_plan_rejects_segment_timeline_overflow() {
        let playlist = MediaPlaylist {
            segments: vec![Segment {
                url: "https://cdn.example/overflow.ts".into(),
                sequence: 1,
                key: None,
                byte_range: None,
                start: Duration::MAX,
                duration: Duration::from_secs(1),
                discontinuity: false,
            }],
            duration_seconds: 1.0,
        };

        assert_eq!(playlist.segment_at_time(Duration::MAX), None);
        assert_eq!(playlist.seek_plan(Duration::MAX), None);
    }

    #[test]
    fn rejects_invalid_hls_segment_durations() {
        assert!(
            parse_media_playlist("#EXTINF:nan,\none.ts", "https://cdn.example/list.m3u8",).is_err()
        );
        assert!(
            parse_media_playlist("#EXTINF:-1,\none.ts", "https://cdn.example/list.m3u8",).is_err()
        );
    }

    #[test]
    fn discontinuity_is_attached_to_the_following_segment_only() {
        let playlist = parse_media_playlist(
            "#EXTM3U\n#EXTINF:2,\none.ts\n#EXT-X-DISCONTINUITY\n#EXTINF:3,\ntwo.ts\n#EXTINF:4,\nthree.ts",
            "https://cdn.example/path/list.m3u8",
        ).unwrap();
        assert_eq!(playlist.segments.len(), 3);
        assert!(!playlist.segments[0].discontinuity);
        assert!(playlist.segments[1].discontinuity);
        assert!(!playlist.segments[2].discontinuity);
    }

    #[test]
    fn failed_hls_cache_replacement_preserves_previous_offline_copy() {
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("track.mp3");
        fs::write(&destination, b"previous-complete-copy").unwrap();
        let missing_temporary = directory.path().join("missing.part");
        assert!(replace_hls_file(&missing_temporary, &destination).is_err());
        assert_eq!(fs::read(&destination).unwrap(), b"previous-complete-copy");
    }

    fn local_http_server(responses: Vec<&'static [u8]>) -> (String, thread::JoinHandle<()>) {
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for response in responses {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                let mut request = Vec::new();
                let mut byte = [0_u8; 1];
                while !request.ends_with(b"\r\n\r\n") {
                    if stream.read(&mut byte).unwrap_or(0) == 0 {
                        break;
                    }
                    request.push(byte[0]);
                }
                stream.write_all(response).unwrap();
                let _ = stream.flush();
            }
        });
        (format!("http://{address}/segment.ts"), handle)
    }

    #[test]
    fn retries_transient_hls_http_status_before_returning_segment() {
        let (url, server) = local_http_server(vec![
            b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\ntest",
        ]);
        let bytes = get_bytes_with_range(&Client::new(), &url, &HashMap::new(), 16, None).unwrap();
        server.join().unwrap();
        assert_eq!(bytes, b"test");
    }

    #[test]
    fn retries_hls_segment_when_response_body_is_truncated() {
        let (url, server) = local_http_server(vec![
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\nabc",
            b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\nConnection: close\r\n\r\ntest",
        ]);
        let bytes = get_bytes_with_range(&Client::new(), &url, &HashMap::new(), 16, None).unwrap();
        server.join().unwrap();
        assert_eq!(bytes, b"test");
    }

    #[test]
    fn hls_request_retry_policy_only_retries_transient_http_statuses() {
        assert!(retryable_http_status(reqwest::StatusCode::REQUEST_TIMEOUT));
        assert!(retryable_http_status(
            reqwest::StatusCode::TOO_MANY_REQUESTS
        ));
        assert!(retryable_http_status(reqwest::StatusCode::BAD_GATEWAY));
        assert!(retryable_http_status(
            reqwest::StatusCode::SERVICE_UNAVAILABLE
        ));
        assert!(!retryable_http_status(reqwest::StatusCode::BAD_REQUEST));
        assert!(!retryable_http_status(reqwest::StatusCode::NOT_FOUND));
        assert!(!retryable_http_status(reqwest::StatusCode::OK));
    }

    #[test]
    fn hls_request_retry_backoff_is_bounded_and_exponential() {
        assert_eq!(retry_delay(0), Duration::from_millis(150));
        assert_eq!(retry_delay(1), Duration::from_millis(300));
        assert_eq!(retry_delay(2), Duration::from_millis(600));
        assert_eq!(retry_delay(3), Duration::from_millis(1_200));
        assert_eq!(retry_delay(20), Duration::from_millis(1_200));
    }

    #[test]
    fn cancelled_hls_retry_wait_stops_without_waiting_for_full_backoff() {
        let cancelled = AtomicBool::new(true);
        assert!(wait_before_retry(Duration::from_secs(2), Some(&cancelled)).is_err());
    }

    #[test]
    fn bounded_hls_reader_accepts_exact_limit_and_rejects_oversized_chunked_body() {
        assert_eq!(read_limited(&b"1234"[..], 4).unwrap(), b"1234");
        assert!(read_limited(&b"12345"[..], 4).is_err());
        assert_eq!(read_limited(&b""[..], 0).unwrap(), b"");
    }

    #[test]
    fn demuxer_can_drain_incremental_audio_without_retaining_prior_chunks() {
        let mut demuxer = TsAudioDemuxer {
            output: vec![7_u8; 2048],
            ..TsAudioDemuxer::default()
        };
        let drained = demuxer.drain_output();
        assert_eq!(drained.len(), 2048);
        assert!(demuxer.output.is_empty());
        assert_eq!(
            demuxer.finish_streamed(drained.len() as u64).unwrap(),
            "mp3"
        );
    }

    #[test]
    fn demuxer_preserves_partial_transport_packets_between_pushes() {
        let mut demuxer = TsAudioDemuxer::default();
        let mut packet = [0xff_u8; 188];
        packet[0] = 0x47;
        packet[1] = 0x1f;
        packet[2] = 0xff;
        packet[3] = 0x10;

        demuxer.push(&packet[..73]);
        assert_eq!(demuxer.packet_remainder.len(), 73);

        demuxer.push(&packet[73..]);
        assert!(demuxer.packet_remainder.is_empty());
    }

    #[test]
    fn demuxer_discards_malformed_transport_prefix_and_resynchronizes() {
        let mut demuxer = TsAudioDemuxer::default();
        let mut input = vec![0_u8; 188];
        input.extend_from_slice(&[0x47, 0x1f, 0xff, 0x10]);
        input.resize(376, 0xff);
        demuxer.push(&input);
        assert!(demuxer.packet_remainder.is_empty());
    }

    #[test]
    fn demuxer_bounds_unmatched_transport_carry_to_one_packet() {
        let mut demuxer = TsAudioDemuxer::default();
        demuxer.push(&[0_u8; 4096]);
        assert_eq!(demuxer.packet_remainder.len(), 187);
    }

    #[test]
    fn streamed_demuxer_rejects_truncated_output() {
        assert!(TsAudioDemuxer::default().finish_streamed(1023).is_err());
    }

    #[test]
    fn parses_segment_order_sequence_duration_and_aes_key() {
        let playlist = parse_media_playlist(
            "#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:9\n#EXT-X-KEY:METHOD=AES-128,URI=\"keys/key.bin\",IV=0x1\n#EXTINF:3.5,\none.ts\n#EXTINF:4,\ntwo.ts",
            "https://cdn.example/path/list.m3u8",
        ).unwrap();
        assert_eq!(playlist.segments.len(), 2);
        assert_eq!(playlist.segments[0].sequence, 9);
        assert_eq!(playlist.segments[1].sequence, 10);
        assert!(!playlist.segments[0].discontinuity);
        assert!(!playlist.segments[1].discontinuity);
        assert_eq!(playlist.duration_seconds, 7.5);
        let key = playlist.segments[0].key.as_ref().unwrap();
        assert_eq!(key.url, "https://cdn.example/path/keys/key.bin");
        assert_eq!(key.iv.unwrap()[15], 1);
    }

    #[test]
    fn resolves_relative_segments_and_disables_encryption() {
        let playlist = parse_media_playlist(
            "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"key\"\nseg/one.ts\n#EXT-X-KEY:METHOD=NONE\n../two.ts",
            "https://cdn.example/a/list.m3u8",
        ).unwrap();
        assert_eq!(playlist.segments[0].url, "https://cdn.example/a/seg/one.ts");
        assert!(playlist.segments[1].key.is_none());
        assert_eq!(playlist.segments[1].url, "https://cdn.example/two.ts");
    }

    #[test]
    fn rejects_unsupported_encryption_and_bad_iv() {
        assert!(parse_media_playlist(
            "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"k\"\na.ts",
            "https://x/a"
        )
        .is_err());
        assert!(parse_media_playlist(
            "#EXT-X-KEY:METHOD=AES-128,URI=\"k\",IV=0xGG\na.ts",
            "https://x/a"
        )
        .is_err());
    }

    #[test]
    fn derives_default_iv_from_media_sequence() {
        assert_eq!(sequence_iv(7)[15], 7);
        assert_eq!(sequence_iv(0x0102)[14..], [1, 2]);
    }
}
