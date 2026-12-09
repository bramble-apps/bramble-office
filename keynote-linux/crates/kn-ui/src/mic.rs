//! Recording the default microphone to a WAV file (Insert > Record Audio, Play > Record
//! Slideshow). Windows records it itself (WASAPI, through cpal); Linux runs PipeWire's
//! `pw-record`, else ALSA's `arecord`.

use std::io::{Seek, SeekFrom, Write};
use std::path::Path;

/// A recording in progress; [`Mic::stop`] finishes the file.
pub struct Mic {
    inner: Inner,
}

enum Inner {
    Process(std::process::Child),
    #[cfg(target_os = "windows")]
    Native(native::Capture),
}

/// Start recording the default microphone into `path` (a WAV file).
pub fn start(path: &Path) -> std::io::Result<Mic> {
    #[cfg(target_os = "windows")]
    {
        native::start(path).map(|c| Mic { inner: Inner::Native(c) }).map_err(std::io::Error::other)
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::process::{Command, Stdio};
        Command::new("pw-record")
            .args(["--rate", "48000", "--channels", "2"])
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .or_else(|_| Command::new("arecord").args(["-f", "dat"]).arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn())
            .map(|c| Mic { inner: Inner::Process(c) })
    }
}

impl Mic {
    /// Stop recording and finish the WAV file.
    pub fn stop(self) {
        match self.inner {
            Inner::Process(mut child) => {
                // SIGINT lets the recorder finish the WAV header
                let _ = std::process::Command::new("kill").args(["-INT", &child.id().to_string()]).status();
                let t0 = std::time::Instant::now();
                while t0.elapsed() < std::time::Duration::from_secs(3) {
                    if let Ok(Some(_)) = child.try_wait() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                let _ = child.kill();
                let _ = child.wait();
            }
            #[cfg(target_os = "windows")]
            Inner::Native(c) => c.stop(),
        }
    }
}

/// A 16-bit PCM WAV file written as the samples come; the sizes go in the header at the end.
pub struct Wav<W: Write + Seek> {
    out: W,
    bytes: u32,
}

impl Wav<std::io::BufWriter<std::fs::File>> {
    pub fn create(path: &Path, rate: u32, channels: u16) -> std::io::Result<Self> {
        Wav::new(std::io::BufWriter::new(std::fs::File::create(path)?), rate, channels)
    }
}

impl<W: Write + Seek> Wav<W> {
    pub fn new(mut out: W, rate: u32, channels: u16) -> std::io::Result<Self> {
        let align = channels * 2;
        out.write_all(b"RIFF")?;
        out.write_all(&36u32.to_le_bytes())?;
        out.write_all(b"WAVEfmt ")?;
        out.write_all(&16u32.to_le_bytes())?;
        out.write_all(&1u16.to_le_bytes())?;
        out.write_all(&channels.to_le_bytes())?;
        out.write_all(&rate.to_le_bytes())?;
        out.write_all(&(rate * align as u32).to_le_bytes())?;
        out.write_all(&align.to_le_bytes())?;
        out.write_all(&16u16.to_le_bytes())?;
        out.write_all(b"data")?;
        out.write_all(&0u32.to_le_bytes())?;
        Ok(Wav { out, bytes: 0 })
    }

    pub fn write(&mut self, samples: impl Iterator<Item = i16>) -> std::io::Result<()> {
        for s in samples {
            self.out.write_all(&s.to_le_bytes())?;
            self.bytes = self.bytes.saturating_add(2);
        }
        Ok(())
    }

    /// Put the sizes in the header and flush.
    pub fn finish(mut self) -> std::io::Result<W> {
        self.out.seek(SeekFrom::Start(4))?;
        self.out.write_all(&(36u32.saturating_add(self.bytes)).to_le_bytes())?;
        self.out.seek(SeekFrom::Start(40))?;
        self.out.write_all(&self.bytes.to_le_bytes())?;
        self.out.seek(SeekFrom::End(0))?;
        self.out.flush()?;
        Ok(self.out)
    }
}

#[cfg(target_os = "windows")]
mod native {
    use super::Wav;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use std::path::Path;
    use std::sync::mpsc;
    use std::sync::{Arc, Mutex};

    type Out = Arc<Mutex<Option<Wav<std::io::BufWriter<std::fs::File>>>>>;

    /// The stream lives on its own thread (it may not be moved between threads).
    pub struct Capture {
        stop: mpsc::Sender<()>,
        thread: std::thread::JoinHandle<()>,
    }

    impl Capture {
        pub fn stop(self) {
            let _ = self.stop.send(());
            let _ = self.thread.join();
        }
    }

    fn write(out: &Out, samples: impl Iterator<Item = i16>) {
        if let Ok(mut w) = out.lock() {
            if let Some(w) = w.as_mut() {
                let _ = w.write(samples);
            }
        }
    }

    fn open(path: &Path) -> Result<(cpal::Stream, Out), String> {
        let dev = cpal::default_host().default_input_device().ok_or("no microphone found")?;
        let supported = dev.default_input_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let wav = Wav::create(path, config.sample_rate, config.channels).map_err(|e| e.to_string())?;
        let out: Out = Arc::new(Mutex::new(Some(wav)));
        let o = out.clone();
        let err = |e: cpal::Error| eprintln!("microphone: {e}");
        let stream = match format {
            cpal::SampleFormat::F32 => dev.build_input_stream(config, move |d: &[f32], _: &_| write(&o, d.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16)), err, None),
            cpal::SampleFormat::I16 => dev.build_input_stream(config, move |d: &[i16], _: &_| write(&o, d.iter().copied()), err, None),
            cpal::SampleFormat::I32 => dev.build_input_stream(config, move |d: &[i32], _: &_| write(&o, d.iter().map(|s| (s >> 16) as i16)), err, None),
            cpal::SampleFormat::U16 => dev.build_input_stream(config, move |d: &[u16], _: &_| write(&o, d.iter().map(|s| (*s as i32 - 32768) as i16)), err, None),
            f => return Err(format!("the microphone's sample format ({f}) isn't supported")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok((stream, out))
    }

    pub fn start(path: &Path) -> Result<Capture, String> {
        let (stop, stopped) = mpsc::channel::<()>();
        let (ready_tx, ready) = mpsc::channel::<Result<(), String>>();
        let path = path.to_path_buf();
        let thread = std::thread::spawn(move || match open(&path) {
            Ok((stream, out)) => {
                let _ = ready_tx.send(Ok(()));
                let _ = stopped.recv();
                drop(stream);
                if let Some(w) = out.lock().ok().and_then(|mut w| w.take()) {
                    let _ = w.finish();
                }
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
            }
        });
        ready.recv().map_err(|_| "the microphone stopped".to_string())??;
        Ok(Capture { stop, thread })
    }
}

#[cfg(test)]
mod tests {
    /// The WAV header's sizes are filled in when the file is finished.
    #[test]
    fn wav_header() {
        let mut w = super::Wav::new(std::io::Cursor::new(Vec::new()), 48000, 2).unwrap();
        w.write([1i16, -1, 2, -2].into_iter()).unwrap();
        let b = w.finish().unwrap().into_inner();
        assert_eq!(b.len(), 44 + 8);
        assert_eq!(&b[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(b[4..8].try_into().unwrap()), 36 + 8);
        assert_eq!(u16::from_le_bytes(b[22..24].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(b[24..28].try_into().unwrap()), 48000);
        assert_eq!(u32::from_le_bytes(b[28..32].try_into().unwrap()), 48000 * 4);
        assert_eq!(u32::from_le_bytes(b[40..44].try_into().unwrap()), 8);
        assert_eq!(&b[44..46], &1i16.to_le_bytes());
    }
}
