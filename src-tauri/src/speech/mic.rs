use std::sync::mpsc as std_mpsc;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use tokio::sync::{mpsc, oneshot};

use crate::error::{AppError, AppResult};

pub const RATE: u32 = 16_000;

pub enum Heard {
    Sound(Vec<f32>),
    Gone(String),
}

pub struct Mic {
    _stop: std_mpsc::Sender<()>,
}

struct Thinner {
    step: f64,
    at: f64,
    sum: f32,
    n: u32,
}

impl Thinner {
    fn new(rate: u32) -> Self {
        Self {
            step: f64::from(RATE) / f64::from(rate.max(1)),
            at: 0.0,
            sum: 0.0,
            n: 0,
        }
    }

    fn push(&mut self, sample: f32, out: &mut Vec<f32>) {
        self.sum += sample;
        self.n += 1;
        self.at += self.step;
        while self.at >= 1.0 {
            self.at -= 1.0;
            out.push(self.sum / self.n.max(1) as f32);
            if self.at < 1.0 {
                self.sum = 0.0;
                self.n = 0;
            }
        }
    }
}

fn listen<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    out: &mpsc::UnboundedSender<Heard>,
) -> Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels.max(1));
    let mut thin = Thinner::new(config.sample_rate);
    let (sound, gone) = (out.clone(), out.clone());
    device.build_input_stream(
        config,
        move |data: &[T], _| {
            let mut ready = Vec::with_capacity(data.len() / channels);
            for frame in data.chunks(channels) {
                let sum: f32 = frame.iter().map(|s| f32::from_sample(*s)).sum();
                thin.push(sum / frame.len() as f32, &mut ready);
            }
            let _ = sound.send(Heard::Sound(ready));
        },
        move |e| {
            if !matches!(
                e.kind(),
                cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied
            ) {
                let _ = gone.send(Heard::Gone(e.to_string()));
            }
        },
        Some(Duration::from_secs(5)),
    )
}

fn begin(out: &mpsc::UnboundedSender<Heard>) -> Result<cpal::Stream, String> {
    let device = cpal::default_host().default_input_device().ok_or(
        "No microphone was found. Connect one, or pick it in your system's sound settings.",
    )?;
    let found = device
        .default_input_config()
        .map_err(|e| format!("The microphone can't be used: {e}"))?;
    let config = found.config();
    let stream = match found.sample_format() {
        SampleFormat::F32 => listen::<f32>(&device, config, out),
        SampleFormat::I16 => listen::<i16>(&device, config, out),
        SampleFormat::U16 => listen::<u16>(&device, config, out),
        SampleFormat::I32 => listen::<i32>(&device, config, out),
        SampleFormat::I24 => listen::<cpal::I24>(&device, config, out),
        SampleFormat::U8 => listen::<u8>(&device, config, out),
        SampleFormat::I8 => listen::<i8>(&device, config, out),
        other => {
            return Err(format!(
                "The microphone uses a format this app can't read ({other})."
            ));
        }
    }
    .map_err(|e| format!("The microphone can't be used: {e}"))?;
    stream
        .play()
        .map_err(|e| format!("The microphone didn't start: {e}"))?;
    Ok(stream)
}

pub async fn open(out: mpsc::UnboundedSender<Heard>) -> AppResult<Mic> {
    let (stop, stopped) = std_mpsc::channel::<()>();
    let (say, heard) = oneshot::channel();
    std::thread::Builder::new()
        .name("microphone".into())
        .spawn(move || match begin(&out) {
            Ok(stream) => {
                let _ = say.send(Ok(()));
                let _ = stopped.recv();
                drop(stream);
            }
            Err(e) => drop(say.send(Err(e))),
        })
        .map_err(|e| AppError::internal(e.to_string()))?;
    heard
        .await
        .unwrap_or_else(|_| Err("The microphone didn't start.".into()))
        .map_err(AppError::invalid)?;
    Ok(Mic { _stop: stop })
}
