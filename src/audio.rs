use serde::Serialize;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const NUM_BANDS: usize = 32;
const FFT_SIZE: usize = 512;

#[derive(Debug, Clone, Serialize)]
pub struct AudioSnapshot {
    pub active: bool,
    pub rms: f32,
    pub bands: Vec<f32>,
}

impl Default for AudioSnapshot {
    fn default() -> Self {
        Self {
            active: false,
            rms: 0.0,
            bands: vec![0.0; NUM_BANDS],
        }
    }
}

pub struct AudioService {
    latest: Arc<Mutex<AudioSnapshot>>,
    paused: Arc<AtomicBool>,
}

pub type SharedAudioService = Arc<AudioService>;

impl AudioService {
    pub fn start() -> SharedAudioService {
        let latest = Arc::new(Mutex::new(AudioSnapshot::default()));
        let paused = Arc::new(AtomicBool::new(false));

        #[cfg(windows)]
        {
            let latest_bg = latest.clone();
            let paused_bg = paused.clone();
            std::thread::spawn(move || {
                run_wasapi_loopback(latest_bg, paused_bg);
            });
        }

        Arc::new(Self { latest, paused })
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> AudioSnapshot {
        self.latest.lock().unwrap().clone()
    }
}

/// Pure-Rust in-place radix-2 Cooley-Tukey FFT (`re.len() == im.len() == power of two`).
fn fft_in_place(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);

    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    // Butterfly stages
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let ang = -2.0 * PI / len as f32;
        let wlen_r = ang.cos();
        let wlen_i = ang.sin();
        for start in (0..n).step_by(len) {
            let (mut wr, mut wi) = (1.0f32, 0.0f32);
            for k in 0..half {
                let u_r = re[start + k];
                let u_i = im[start + k];
                let v_r = re[start + k + half] * wr - im[start + k + half] * wi;
                let v_i = re[start + k + half] * wi + im[start + k + half] * wr;

                re[start + k] = u_r + v_r;
                im[start + k] = u_i + v_i;
                re[start + k + half] = u_r - v_r;
                im[start + k + half] = u_i - v_i;

                let next_wr = wr * wlen_r - wi * wlen_i;
                wi = wr * wlen_i + wi * wlen_r;
                wr = next_wr;
            }
        }
        len <<= 1;
    }
}

/// Maps `FFT_SIZE` mono time-domain samples into `NUM_BANDS` logarithmically spaced magnitudes in `0.0..=1.0`.
fn compute_bands(samples: &[f32; FFT_SIZE], sample_rate: u32) -> (f32, [f32; NUM_BANDS]) {
    let mut re = [0.0f32; FFT_SIZE];
    let mut im = [0.0f32; FFT_SIZE];

    let mut sum_sq = 0.0f32;
    for i in 0..FFT_SIZE {
        let s = samples[i];
        sum_sq += s * s;
        let hann = 0.5 * (1.0 - (2.0 * PI * i as f32 / (FFT_SIZE - 1) as f32).cos());
        re[i] = s * hann;
    }
    let rms = (sum_sq / FFT_SIZE as f32).sqrt();

    fft_in_place(&mut re, &mut im);

    let nyquist = (sample_rate.max(8000) as f32) * 0.5;
    let bin_hz = nyquist / (FFT_SIZE / 2) as f32;
    let min_hz = 48.0f32;
    let max_hz = 13_500.0f32.min(nyquist * 0.92);
    let ratio = (max_hz / min_hz).powf(1.0 / NUM_BANDS as f32);

    let mut out = [0.0f32; NUM_BANDS];
    let norm = 2.0 / FFT_SIZE as f32;

    for (b, slot) in out.iter_mut().enumerate() {
        let f0 = min_hz * ratio.powi(b as i32);
        let f1 = f0 * ratio;
        let i0 = ((f0 / bin_hz).floor() as usize).clamp(1, FFT_SIZE / 2 - 1);
        let i1 = ((f1 / bin_hz).ceil() as usize).clamp(i0, FFT_SIZE / 2 - 1);

        let mut peak = 0.0f32;
        for bin in i0..=i1 {
            let mag = (re[bin] * re[bin] + im[bin] * im[bin]).sqrt() * norm;
            if mag > peak {
                peak = mag;
            }
        }
        // Perceptual tilt + log compression for crisp visualizers
        let tilt = 1.0 + (b as f32 / NUM_BANDS as f32) * 1.6;
        let scaled = ((peak * tilt * 18.0).ln_1p() / 2.2).clamp(0.0, 1.0);
        *slot = scaled;
    }

    (rms, out)
}

#[cfg(windows)]
fn run_wasapi_loopback(latest: Arc<Mutex<AudioSnapshot>>, paused: Arc<AtomicBool>) {
    use std::time::Duration;
    use windows::Win32::Media::Audio::{
        AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
        IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
        WAVEFORMATEX, WAVEFORMATEXTENSIBLE, eConsole, eMultimedia, eRender,
    };
    use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;
    use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    unsafe fn device_id_string(dev: &IMMDevice) -> Option<String> {
        let pw = unsafe { dev.GetId().ok()? };
        let s = unsafe { pw.to_string().ok() };
        unsafe { CoTaskMemFree(Some(pw.0 as *const core::ffi::c_void)) };
        s
    }

    unsafe fn default_render_device(enumerator: &IMMDeviceEnumerator) -> windows::core::Result<IMMDevice> {
        unsafe {
            enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eConsole))
        }
    }

    loop {
        if paused.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(250));
            continue;
        }
        if let Err(_e) = capture_session(&latest, &paused) {
            // Decay gently to silence and retry (e.g., if user switched headphones/output device)
            if let Ok(mut guard) = latest.lock() {
                guard.active = false;
                guard.rms = 0.0;
                for v in &mut guard.bands {
                    *v *= 0.5;
                }
            }
            std::thread::sleep(Duration::from_millis(900));
        }
    }

    fn capture_session(
        latest: &Arc<Mutex<AudioSnapshot>>,
        paused: &Arc<AtomicBool>,
    ) -> windows::core::Result<()> {
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = default_render_device(&enumerator)?;
            let active_dev_id = device_id_string(&device);
            let audio_client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;

            let mix_fmt_ptr = audio_client.GetMixFormat()?;
            let mix_fmt = *mix_fmt_ptr;
            let channels = mix_fmt.nChannels.max(1) as usize;
            let sample_rate = mix_fmt.nSamplesPerSec.max(44100);
            let bits = mix_fmt.wBitsPerSample;
            let format_tag = mix_fmt.wFormatTag as u32;

            // Determine whether samples are IEEE f32 or integer PCM (16/24/32-bit)
            let is_float = if format_tag == WAVE_FORMAT_IEEE_FLOAT {
                true
            } else if format_tag == WAVE_FORMAT_EXTENSIBLE && bits == 32 {
                let ext = &*(mix_fmt_ptr as *const WAVEFORMATEXTENSIBLE);
                ext.SubFormat.data1 == 3
            } else {
                false
            };

            // 50ms buffer duration in 100-ns units
            let hns_duration = 500_000i64;
            let init_res = audio_client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                AUDCLNT_STREAMFLAGS_LOOPBACK,
                hns_duration,
                0,
                mix_fmt_ptr as *const WAVEFORMATEX,
                None,
            );
            CoTaskMemFree(Some(mix_fmt_ptr as *const core::ffi::c_void));
            init_res?;

            let capture: IAudioCaptureClient = audio_client.GetService()?;
            audio_client.Start()?;

            let mut ring = [0.0f32; FFT_SIZE];
            let mut ring_pos = 0usize;
            let mut smoothed = [0.0f32; NUM_BANDS];
            let mut silent_ticks = 0u32;
            let mut device_check_ticks = 0u32;
            // Cava-style automatic sensitivity (AGC) so low-volume playback (10-35%) still
            // produces vivid full-range bars while loud playback stays unclipped.
            let mut agc_peak = 0.35f32;

            loop {
                device_check_ticks = device_check_ticks.wrapping_add(1);
                if device_check_ticks.is_multiple_of(90)
                    && let Ok(cur_dev) = default_render_device(&enumerator)
                        && device_id_string(&cur_dev) != active_dev_id {
                            let _ = audio_client.Stop();
                            return Ok(());
                        }

                if paused.load(Ordering::Relaxed) {
                    // Drain any queued packets cheaply and sleep longer while widgets are occluded
                    while let Ok(pkt_len) = capture.GetNextPacketSize() {
                        if pkt_len == 0 {
                            break;
                        }
                        let mut data_ptr = std::ptr::null_mut();
                        let mut num_frames = 0u32;
                        let mut flags = 0u32;
                        if capture
                            .GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)
                            .is_ok()
                        {
                            let _ = capture.ReleaseBuffer(num_frames);
                        } else {
                            break;
                        }
                    }
                    std::thread::sleep(Duration::from_millis(250));
                    continue;
                }

                let sleep_ms = if silent_ticks >= 30 { 100 } else { 16 };
                std::thread::sleep(Duration::from_millis(sleep_ms));

                let mut got_audio = false;
                loop {
                    let pkt_len = capture.GetNextPacketSize()?;
                    if pkt_len == 0 {
                        break;
                    }

                    let mut data_ptr = std::ptr::null_mut();
                    let mut num_frames = 0u32;
                    let mut flags = 0u32;
                    capture.GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)?;

                    let is_silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32) != 0;
                    if is_silent || data_ptr.is_null() {
                        for _ in 0..num_frames {
                            ring[ring_pos] = 0.0;
                            ring_pos = (ring_pos + 1) % FFT_SIZE;
                        }
                    } else if is_float && bits == 32 {
                        got_audio = true;
                        let slice = std::slice::from_raw_parts(
                            data_ptr as *const f32,
                            num_frames as usize * channels,
                        );
                        for frame in slice.chunks_exact(channels) {
                            let mono = frame.iter().copied().sum::<f32>() / channels as f32;
                            ring[ring_pos] = mono;
                            ring_pos = (ring_pos + 1) % FFT_SIZE;
                        }
                    } else if !is_float && bits == 32 {
                        got_audio = true;
                        let slice = std::slice::from_raw_parts(
                            data_ptr as *const i32,
                            num_frames as usize * channels,
                        );
                        for frame in slice.chunks_exact(channels) {
                            let mono = frame
                                .iter()
                                .map(|&s| (s as f64 / 2_147_483_648.0) as f32)
                                .sum::<f32>()
                                / channels as f32;
                            ring[ring_pos] = mono;
                            ring_pos = (ring_pos + 1) % FFT_SIZE;
                        }
                    } else if bits == 24 {
                        got_audio = true;
                        let bytes_per_frame = 3 * channels;
                        let raw_bytes = std::slice::from_raw_parts(
                            data_ptr as *const u8,
                            num_frames as usize * bytes_per_frame,
                        );
                        for frame in raw_bytes.chunks_exact(bytes_per_frame) {
                            let mut sum = 0.0f32;
                            for c in 0..channels {
                                let base = c * 3;
                                let v = ((frame[base + 2] as i32) << 24
                                    | (frame[base + 1] as i32) << 16
                                    | (frame[base] as i32) << 8)
                                    >> 8;
                                sum += v as f32 / 8_388_608.0;
                            }
                            ring[ring_pos] = sum / channels as f32;
                            ring_pos = (ring_pos + 1) % FFT_SIZE;
                        }
                    } else if bits == 16 {
                        got_audio = true;
                        let slice = std::slice::from_raw_parts(
                            data_ptr as *const i16,
                            num_frames as usize * channels,
                        );
                        for frame in slice.chunks_exact(channels) {
                            let mono = frame.iter().map(|&s| s as f32 / 32768.0).sum::<f32>()
                                / channels as f32;
                            ring[ring_pos] = mono;
                            ring_pos = (ring_pos + 1) % FFT_SIZE;
                        }
                    }

                    capture.ReleaseBuffer(num_frames)?;
                }

                // Linearize ring buffer for FFT
                let mut ordered = [0.0f32; FFT_SIZE];
                for i in 0..FFT_SIZE {
                    ordered[i] = ring[(ring_pos + i) % FFT_SIZE];
                }

                let (rms, mut raw_bands) = if got_audio {
                    silent_ticks = 0;
                    compute_bands(&ordered, sample_rate)
                } else {
                    silent_ticks = silent_ticks.saturating_add(1);
                    (0.0, [0.0f32; NUM_BANDS])
                };

                // Adaptive auto-sensitivity (Cava autosens): normalize lively spectrum across volumes
                if rms > 0.00035 {
                    let frame_max = raw_bands.iter().copied().fold(0.0f32, f32::max);
                    if frame_max > agc_peak {
                        agc_peak = agc_peak * 0.60 + frame_max * 0.40;
                    } else {
                        agc_peak = (agc_peak * 0.985 + frame_max * 0.015).max(0.075);
                    }
                    let gain = (0.82 / agc_peak).clamp(1.0, 7.5);
                    for b in &mut raw_bands {
                        *b = (*b * gain).clamp(0.0, 1.0);
                    }
                }

                // Smooth attack/decay
                for i in 0..NUM_BANDS {
                    let target = raw_bands[i];
                    if target > smoothed[i] {
                        smoothed[i] = smoothed[i] * 0.35 + target * 0.65;
                    } else {
                        smoothed[i] = smoothed[i] * 0.80 + target * 0.20;
                    }
                    if smoothed[i] < 0.004 {
                        smoothed[i] = 0.0;
                    }
                }

                let active =
                    rms > 0.00035 || (silent_ticks < 20 && smoothed.iter().any(|&v| v > 0.015));
                if let Ok(mut guard) = latest.lock() {
                    guard.active = active;
                    guard.rms = (rms * 1000.0).round() / 1000.0;
                    guard.bands.copy_from_slice(&smoothed);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_detects_sine_wave_energy() {
        let sr = 48_000u32;
        let freq = 440.0f32;
        let mut samples = [0.0f32; FFT_SIZE];
        for (i, sample) in samples.iter_mut().enumerate() {
            *sample = (2.0 * PI * freq * i as f32 / sr as f32).sin() * 0.6;
        }
        let (rms, bands) = compute_bands(&samples, sr);
        assert!(rms > 0.35);
        assert!(bands.iter().copied().fold(0.0f32, f32::max) > 0.3);
    }

    #[test]
    fn silence_produces_zero_bands() {
        let samples = [0.0f32; FFT_SIZE];
        let (rms, bands) = compute_bands(&samples, 48_000);
        assert_eq!(rms, 0.0);
        assert!(bands.iter().all(|&b| b == 0.0));
    }
}
