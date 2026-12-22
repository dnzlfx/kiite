//! 3-stage playback engine coordinating decoder thread, lock-free ring buffer, and output.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use psyonic_core::{PlaybackState, PlayerCommand, PlayerEvent, TrackId};
use rtrb::{Producer, RingBuffer};

use crate::AudioEngine;
use crate::callback::AudioRenderer;
use crate::decoder::SymphoniaDecoder;
use crate::error::AudioError;
use crate::output::CpalOutput;
use crate::shared::SharedAudioState;
use crate::source::MediaInput;

/// Default ring buffer headroom in milliseconds (~264 KiB at 44.1 kHz stereo `f32`).
pub const DEFAULT_RING_BUFFER_MS: u32 = 1_500;

const COMMAND_QUEUE_CAPACITY: usize = 64;
const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(5);

enum EngineCommand {
    LoadAndPlay(MediaInput),
    Pause,
    Resume,
    TogglePlayPause,
    Stop,
    SeekMs(u64),
    SetVolumePercent(u8),
    Shutdown,
}

/// Real-time safe playback engine backed by a dedicated decoder thread and `rtrb` ring buffer.
pub struct PlaybackEngine {
    cmd_tx: SyncSender<EngineCommand>,
    event_rx: Receiver<PlayerEvent>,
    shared: Arc<SharedAudioState>,
    worker: Option<JoinHandle<()>>,
    output_stop_tx: Option<SyncSender<()>>,
    output_thread: Option<JoinHandle<()>>,
}

impl PlaybackEngine {
    /// Creates a playback engine connected to the system default `cpal` output device.
    ///
    /// `cpal::Stream` is kept on a dedicated output-owner thread so `PlaybackEngine` remains
    /// safely `Send` across all platforms without `unsafe`.
    ///
    /// # Errors
    ///
    /// Returns [`AudioError::OutputDevice`] if the default audio output cannot be opened.
    pub fn new_with_cpal(ring_capacity_frames: usize) -> Result<Self, AudioError> {
        let shared = Arc::new(SharedAudioState::new(48_000));
        let sample_capacity = ring_capacity_frames.max(256).saturating_mul(2);
        let (producer, consumer) = RingBuffer::<f32>::new(sample_capacity);

        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(u32, u16), AudioError>>(1);
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        let output_shared = Arc::clone(&shared);
        let output_thread = thread::Builder::new()
            .name(String::from("psyonic-output-owner"))
            .spawn(move || {
                let output = match CpalOutput::open_default(consumer, &output_shared) {
                    Ok(out) => {
                        let _ = ready_tx.send(Ok((out.sample_rate_hz(), out.channels())));
                        out
                    }
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                        return;
                    }
                };
                // Park until PlaybackEngine is dropped, then drop `output` on its creator thread.
                let _ = stop_rx.recv();
                drop(output);
            })
            .map_err(|err| {
                AudioError::OutputDevice(format!("failed to spawn output owner: {err}"))
            })?;

        let (sample_rate, channels) = ready_rx
            .recv()
            .map_err(|_| AudioError::OutputDevice(String::from("output owner terminated")))??;

        let (cmd_tx, cmd_rx) = mpsc::sync_channel(COMMAND_QUEUE_CAPACITY);
        let (event_tx, event_rx) = mpsc::channel();
        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name(String::from("psyonic-decoder"))
            .spawn(move || {
                decoder_loop(
                    &cmd_rx,
                    &event_tx,
                    producer,
                    &worker_shared,
                    sample_rate,
                    channels,
                );
            })
            .map_err(|err| AudioError::OutputDevice(format!("failed to spawn decoder: {err}")))?;

        Ok(Self {
            cmd_tx,
            event_rx,
            shared,
            worker: Some(worker),
            output_stop_tx: Some(stop_tx),
            output_thread: Some(output_thread),
        })
    }

    /// Creates a headless playback engine returning its [`AudioRenderer`] for deterministic tests
    /// or custom audio sinks.
    #[must_use]
    pub fn new_headless(
        sample_rate_hz: u32,
        channels: u16,
        ring_capacity_frames: usize,
    ) -> (Self, AudioRenderer) {
        let shared = Arc::new(SharedAudioState::new(sample_rate_hz));
        let ch = usize::from(channels.max(1));
        let sample_capacity = ring_capacity_frames.max(256).saturating_mul(ch);
        let (producer, consumer) = RingBuffer::<f32>::new(sample_capacity);
        let renderer = AudioRenderer::new(consumer, Arc::clone(&shared), channels);

        let (cmd_tx, cmd_rx) = mpsc::sync_channel(COMMAND_QUEUE_CAPACITY);
        let (event_tx, event_rx) = mpsc::channel();
        let worker_shared = Arc::clone(&shared);
        let worker = thread::spawn(move || {
            decoder_loop(
                &cmd_rx,
                &event_tx,
                producer,
                &worker_shared,
                sample_rate_hz,
                channels,
            );
        });

        let engine = Self {
            cmd_tx,
            event_rx,
            shared,
            worker: Some(worker),
            output_stop_tx: None,
            output_thread: None,
        };
        (engine, renderer)
    }

    /// Queues a new media source for decoding and playback without blocking.
    ///
    /// # Errors
    ///
    /// Returns [`AudioError::CommandQueueFull`] or [`AudioError::EngineStopped`] if the command
    /// cannot be delivered.
    pub fn load_and_play(&mut self, input: MediaInput) -> Result<(), AudioError> {
        self.send_command(EngineCommand::LoadAndPlay(input))
    }

    /// Drains all pending [`PlayerEvent`] values emitted by the decoder thread without blocking.
    pub fn drain_events(&mut self) -> Vec<PlayerEvent> {
        self.event_rx.try_iter().collect()
    }

    /// Returns the approximate current playback position in milliseconds.
    #[must_use]
    pub fn position_ms(&self) -> u64 {
        self.shared.position_ms()
    }

    /// Returns the current volume percentage (`0..=100`).
    #[must_use]
    pub fn volume_percent(&self) -> u8 {
        self.shared.volume_percent()
    }

    /// Returns the cumulative count of audio callback underruns.
    #[must_use]
    pub fn underrun_count(&self) -> u64 {
        self.shared.underrun_count()
    }

    fn send_command(&self, cmd: EngineCommand) -> Result<(), AudioError> {
        match self.cmd_tx.try_send(cmd) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(_)) => Err(AudioError::CommandQueueFull),
            Err(TrySendError::Disconnected(_)) => Err(AudioError::EngineStopped),
        }
    }
}

impl AudioEngine for PlaybackEngine {
    fn handle_command(&mut self, command: PlayerCommand) -> Result<(), String> {
        match command {
            PlayerCommand::PlayTrack(_) => Err(String::from(
                "use PlaybackEngine::load_and_play with a resolved MediaInput",
            )),
            PlayerCommand::Pause => self
                .send_command(EngineCommand::Pause)
                .map_err(|e| e.to_string()),
            PlayerCommand::Resume => self
                .send_command(EngineCommand::Resume)
                .map_err(|e| e.to_string()),
            PlayerCommand::TogglePlayPause => self
                .send_command(EngineCommand::TogglePlayPause)
                .map_err(|e| e.to_string()),
            PlayerCommand::Stop => self
                .send_command(EngineCommand::Stop)
                .map_err(|e| e.to_string()),
            PlayerCommand::SeekMs(ms) => self
                .send_command(EngineCommand::SeekMs(ms))
                .map_err(|e| e.to_string()),
            PlayerCommand::SetVolumePercent(vol) => {
                let clamped = self.shared.set_volume_percent(vol);
                self.send_command(EngineCommand::SetVolumePercent(clamped))
                    .map_err(|e| e.to_string())
            }
            PlayerCommand::SetEq(eq) => {
                self.shared.set_eq(eq);
                Ok(())
            }
            // Queue-level commands are orchestrated by `psyonic-app` / `PlayQueue`.
            PlayerCommand::NextTrack
            | PlayerCommand::PreviousTrack
            | PlayerCommand::SetRepeatMode(_)
            | PlayerCommand::SetShuffle(_) => Ok(()),
        }
    }

    fn state(&self) -> PlaybackState {
        self.shared.state()
    }
}

impl Drop for PlaybackEngine {
    fn drop(&mut self) {
        let _ = self.cmd_tx.try_send(EngineCommand::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        if let Some(stop_tx) = self.output_stop_tx.take() {
            let _ = stop_tx.try_send(());
        }
        if let Some(output_thread) = self.output_thread.take() {
            let _ = output_thread.join();
        }
    }
}

struct ActiveTrack {
    _track_id: TrackId,
    decoder: SymphoniaDecoder,
}

fn decoder_loop(
    cmd_rx: &Receiver<EngineCommand>,
    event_tx: &mpsc::Sender<PlayerEvent>,
    mut producer: Producer<f32>,
    shared: &SharedAudioState,
    sample_rate_hz: u32,
    channels: u16,
) {
    let mut active: Option<ActiveTrack> = None;
    let mut pending = Vec::<f32>::new();
    let mut pending_offset = 0_usize;

    loop {
        // 1. Drain all pending commands non-blockingly.
        loop {
            match cmd_rx.try_recv() {
                Ok(EngineCommand::Shutdown) | Err(TryRecvError::Disconnected) => return,
                Ok(cmd) => handle_worker_command(
                    cmd,
                    &mut active,
                    &mut pending,
                    &mut pending_offset,
                    shared,
                    event_tx,
                ),
                Err(TryRecvError::Empty) => break,
            }
        }

        // 2. If the RT callback finished draining an ended stream, emit Stopped.
        if active.is_some() && shared.is_end_of_stream() && shared.is_finished() {
            active = None;
            pending.clear();
            pending_offset = 0;
            shared.set_end_of_stream(false);
            shared.clear_finished();
            shared.set_playing(false);
            shared.set_state(PlaybackState::Stopped);
            let _ = event_tx.send(PlayerEvent::StateChanged(PlaybackState::Stopped));
            let _ = event_tx.send(PlayerEvent::TrackChanged(None));
        }

        // 3. Push any pending samples into the ring buffer, or decode the next packet.
        let should_decode = active.is_some()
            && matches!(
                shared.state(),
                PlaybackState::Playing | PlaybackState::Paused
            )
            && !shared.is_end_of_stream();

        if !should_decode {
            if let Ok(cmd) = cmd_rx.recv_timeout(IDLE_POLL_INTERVAL) {
                if matches!(cmd, EngineCommand::Shutdown) {
                    return;
                }
                handle_worker_command(
                    cmd,
                    &mut active,
                    &mut pending,
                    &mut pending_offset,
                    shared,
                    event_tx,
                );
            }
            continue;
        }

        if pending_offset < pending.len() {
            let written = push_samples(&mut producer, &pending[pending_offset..]);
            pending_offset += written;
            if pending_offset >= pending.len() {
                pending.clear();
                pending_offset = 0;
            } else if let Ok(cmd) = cmd_rx.recv_timeout(IDLE_POLL_INTERVAL) {
                if matches!(cmd, EngineCommand::Shutdown) {
                    return;
                }
                handle_worker_command(
                    cmd,
                    &mut active,
                    &mut pending,
                    &mut pending_offset,
                    shared,
                    event_tx,
                );
            }
            continue;
        }

        if let Some(track) = active.as_mut() {
            match track
                .decoder
                .decode_next_interleaved(sample_rate_hz, channels, &mut pending)
            {
                Ok(true) => {
                    pending_offset = 0;
                }
                Ok(false) => {
                    pending.clear();
                    pending_offset = 0;
                    shared.set_end_of_stream(true);
                }
                Err(err) => {
                    active = None;
                    pending.clear();
                    pending_offset = 0;
                    shared.set_playing(false);
                    shared.set_state(PlaybackState::Stopped);
                    let _ = event_tx.send(PlayerEvent::Error(err.to_string()));
                    let _ = event_tx.send(PlayerEvent::StateChanged(PlaybackState::Stopped));
                }
            }
        }
    }
}

fn handle_worker_command(
    cmd: EngineCommand,
    active: &mut Option<ActiveTrack>,
    pending: &mut Vec<f32>,
    pending_offset: &mut usize,
    shared: &SharedAudioState,
    event_tx: &mpsc::Sender<PlayerEvent>,
) {
    match cmd {
        EngineCommand::LoadAndPlay(input) => {
            let track_id = input.track_id.clone();
            pending.clear();
            *pending_offset = 0;
            shared.set_playing(false);
            shared.set_end_of_stream(false);
            shared.clear_finished();
            shared.request_flush();
            shared.set_state(PlaybackState::Loading);
            let _ = event_tx.send(PlayerEvent::StateChanged(PlaybackState::Loading));
            let _ = event_tx.send(PlayerEvent::TrackChanged(Some(track_id.clone())));

            match SymphoniaDecoder::open(input) {
                Ok(decoder) => {
                    if let Some(dur) = decoder.info().duration_ms {
                        let _ = event_tx.send(PlayerEvent::DurationMs(dur));
                    }
                    shared.reset_position_ms(0);
                    shared.set_playing(true);
                    shared.set_state(PlaybackState::Playing);
                    *active = Some(ActiveTrack {
                        _track_id: track_id,
                        decoder,
                    });
                    let _ = event_tx.send(PlayerEvent::StateChanged(PlaybackState::Playing));
                }
                Err(err) => {
                    *active = None;
                    shared.set_playing(false);
                    shared.set_state(PlaybackState::Stopped);
                    let _ = event_tx.send(PlayerEvent::Error(err.to_string()));
                    let _ = event_tx.send(PlayerEvent::StateChanged(PlaybackState::Stopped));
                }
            }
        }
        EngineCommand::Pause => {
            if active.is_some() && shared.state() == PlaybackState::Playing {
                shared.set_playing(false);
                shared.set_state(PlaybackState::Paused);
                let _ = event_tx.send(PlayerEvent::StateChanged(PlaybackState::Paused));
            }
        }
        EngineCommand::Resume => {
            if active.is_some() && shared.state() == PlaybackState::Paused {
                shared.set_playing(true);
                shared.set_state(PlaybackState::Playing);
                let _ = event_tx.send(PlayerEvent::StateChanged(PlaybackState::Playing));
            }
        }
        EngineCommand::TogglePlayPause => match shared.state() {
            PlaybackState::Playing => {
                shared.set_playing(false);
                shared.set_state(PlaybackState::Paused);
                let _ = event_tx.send(PlayerEvent::StateChanged(PlaybackState::Paused));
            }
            PlaybackState::Paused if active.is_some() => {
                shared.set_playing(true);
                shared.set_state(PlaybackState::Playing);
                let _ = event_tx.send(PlayerEvent::StateChanged(PlaybackState::Playing));
            }
            _ => {}
        },
        EngineCommand::Stop => {
            *active = None;
            pending.clear();
            *pending_offset = 0;
            shared.set_playing(false);
            shared.set_end_of_stream(false);
            shared.clear_finished();
            shared.request_flush();
            shared.reset_position_ms(0);
            shared.set_state(PlaybackState::Stopped);
            let _ = event_tx.send(PlayerEvent::StateChanged(PlaybackState::Stopped));
            let _ = event_tx.send(PlayerEvent::TrackChanged(None));
        }
        EngineCommand::SeekMs(target_ms) => {
            if let Some(track) = active.as_mut() {
                match track.decoder.seek_ms(target_ms) {
                    Ok(landed_ms) => {
                        pending.clear();
                        *pending_offset = 0;
                        shared.set_end_of_stream(false);
                        shared.clear_finished();
                        shared.request_flush();
                        shared.reset_position_ms(landed_ms);
                        let _ = event_tx.send(PlayerEvent::PositionMs(landed_ms));
                    }
                    Err(err) => {
                        let _ = event_tx.send(PlayerEvent::Error(err.to_string()));
                    }
                }
            }
        }
        EngineCommand::SetVolumePercent(percent) => {
            let clamped = shared.set_volume_percent(percent);
            let _ = event_tx.send(PlayerEvent::VolumeChanged(clamped));
        }
        EngineCommand::Shutdown => {}
    }
}

/// Safe lock-free push into the SPSC ring buffer using `write_chunk` (zero `unsafe`).
fn push_samples(producer: &mut Producer<f32>, samples: &[f32]) -> usize {
    let available = producer.slots().min(samples.len());
    if available == 0 {
        return 0;
    }
    let Ok(mut chunk) = producer.write_chunk(available) else {
        return 0;
    };
    let (first, second) = chunk.as_mut_slices();
    let n1 = first.len();
    first.copy_from_slice(&samples[..n1]);
    let n2 = second.len();
    second.copy_from_slice(&samples[n1..n1 + n2]);
    chunk.commit_all();
    n1 + n2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decoder::test_utils::make_sine_wav;

    #[test]
    fn headless_engine_plays_pauses_seeks_and_stops_at_eos()
    -> Result<(), Box<dyn std::error::Error>> {
        let (mut engine, mut renderer) = PlaybackEngine::new_headless(44_100, 2, 16_384);
        let wav = make_sine_wav(44_100, 500, 440.0);
        engine.load_and_play(MediaInput::from_bytes(
            TrackId::new("trk-1"),
            wav,
            Some(String::from("wav")),
            Some(String::from("audio/wav")),
        ))?;

        // Give the decoder thread a moment to open and fill the ring buffer.
        let mut saw_nonzero = false;
        let mut buf = [0.0_f32; 1024];
        for _ in 0..50 {
            thread::sleep(Duration::from_millis(2));
            renderer.render_f32(&mut buf);
            if buf.iter().any(|s| s.abs() > 0.05) {
                saw_nonzero = true;
                break;
            }
        }
        assert!(saw_nonzero);
        assert_eq!(engine.state(), PlaybackState::Playing);

        // Volume clamping.
        engine.handle_command(PlayerCommand::SetVolumePercent(200))?;
        assert_eq!(engine.volume_percent(), 100);

        // Pause produces pure silence.
        engine.handle_command(PlayerCommand::Pause)?;
        for _ in 0..20 {
            if engine.state() == PlaybackState::Paused {
                break;
            }
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(engine.state(), PlaybackState::Paused);
        renderer.render_f32(&mut buf);
        assert!(buf.iter().all(|&s| s == 0.0));

        // Resume and seek to 300 ms.
        engine.handle_command(PlayerCommand::Resume)?;
        engine.handle_command(PlayerCommand::SeekMs(300))?;
        for _ in 0..40 {
            thread::sleep(Duration::from_millis(2));
            renderer.render_f32(&mut buf);
            if engine.state() == PlaybackState::Stopped {
                break;
            }
        }
        // Drain until EOS.
        for _ in 0..100 {
            if engine.state() == PlaybackState::Stopped {
                break;
            }
            renderer.render_f32(&mut buf);
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(engine.state(), PlaybackState::Stopped);

        let events = engine.drain_events();
        assert!(events.contains(&PlayerEvent::StateChanged(PlaybackState::Loading)));
        assert!(events.contains(&PlayerEvent::StateChanged(PlaybackState::Playing)));
        assert!(events.contains(&PlayerEvent::StateChanged(PlaybackState::Paused)));
        assert!(events.contains(&PlayerEvent::StateChanged(PlaybackState::Stopped)));
        Ok(())
    }
}
