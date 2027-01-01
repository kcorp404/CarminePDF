//! Windows Open With handoff. A per-user file lock elects one window, and a local named pipe
//! sends later launch arguments to it. No TCP port or network connection is used.

use std::fs::{File, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock, mpsc};
use std::time::{Duration, Instant};

use interprocess::local_socket::{GenericNamespaced, ListenerOptions, prelude::*};
use serde::{Deserialize, Serialize};

const MAX_MESSAGE: usize = 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Launch {
    pub files: Vec<String>,
    pub create_images: bool,
    pub options: Vec<(String, String)>,
}

impl Launch {
    /// A forwarded relative path must be resolved in the launching process. The existing
    /// window may have a different working directory.
    pub fn absolute_files(mut self) -> Self {
        for file in &mut self.files {
            let path = Path::new(file);
            if !path.is_absolute() {
                if let Ok(cwd) = std::env::current_dir() {
                    *file = cwd.join(path).to_string_lossy().into_owned();
                }
            }
        }
        self
    }
}

pub struct Primary {
    pub guard: File,
    pub incoming: mpsc::Receiver<Launch>,
    pub wake: Arc<OnceLock<egui::Context>>,
}

pub enum Start {
    Primary(Primary),
    Forwarded,
}

pub fn start(launch: &Launch) -> io::Result<Start> {
    let base = std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Windows did not provide LocalAppData"))?;
    start_in(&base.join("Carmine"), launch)
}

fn start_in(directory: &Path, launch: &Launch) -> io::Result<Start> {
    std::fs::create_dir_all(directory)?;
    let directory = directory.canonicalize()?;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    directory.to_string_lossy().to_ascii_lowercase().hash(&mut hasher);
    let pipe = format!("carmine-open-{:016x}", hasher.finish());
    let lock = OpenOptions::new().create(true).read(true).write(true).open(directory.join("window.lock"))?;
    match lock.try_lock() {
        Ok(()) => {
            let name = pipe.as_str().to_ns_name::<GenericNamespaced>()?;
            let listener = ListenerOptions::new().name(name).create_sync()?;
            let (sender, incoming) = mpsc::channel();
            let wake = Arc::new(OnceLock::<egui::Context>::new());
            let thread_wake = wake.clone();
            std::thread::Builder::new().name("carmine-open-files".into()).spawn(move || {
                loop {
                    match listener.accept() {
                        Ok(mut stream) => {
                            let sender = sender.clone();
                            let wake = thread_wake.clone();
                            let _ = std::thread::Builder::new().name("carmine-open-request".into()).spawn(move || {
                                let accepted = read_launch(&mut stream).is_ok_and(|request| sender.send(request).is_ok());
                                let _ = stream.write_all(&[u8::from(accepted)]);
                                if accepted && let Some(context) = wake.get() {
                                    context.request_repaint();
                                }
                            });
                        }
                        Err(error) => {
                            log::warn!("open-file handoff listener: {error}");
                            std::thread::sleep(Duration::from_millis(50));
                        }
                    }
                }
            })?;
            Ok(Start::Primary(Primary { guard: lock, incoming, wake }))
        }
        Err(std::fs::TryLockError::WouldBlock) => {
            forward(&pipe, &launch.clone().absolute_files())?;
            Ok(Start::Forwarded)
        }
        Err(std::fs::TryLockError::Error(error)) => Err(error),
    }
}

fn forward(pipe: &str, launch: &Launch) -> io::Result<()> {
    // This launch was just started by the user (Explorer, a shortcut), so Windows lets it take the
    // foreground; pass that on, or the running window may not come forward when it opens the
    // files. Best effort: without it the window still flashes its taskbar button.
    let _ = winsafe::AllowSetForegroundWindow(None);
    // Windows named pipes do not support read or write timeouts through LocalSocketStream.
    // Bound the whole handoff from the launch thread, including a stalled acknowledgment.
    let (sender, receiver) = mpsc::sync_channel(1);
    let pipe = pipe.to_string();
    let launch = launch.clone();
    std::thread::Builder::new().name("carmine-forward-open".into()).spawn(move || {
        let _ = sender.send(forward_inner(&pipe, &launch));
    })?;
    receiver
        .recv_timeout(Duration::from_secs(7))
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "the running Carmine window did not accept the file"))?
}

fn forward_inner(pipe: &str, launch: &Launch) -> io::Result<()> {
    let bytes = serde_json::to_vec(launch).map_err(io::Error::other)?;
    let length = u32::try_from(bytes.len()).map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "too many files to open"))?;
    if bytes.len() > MAX_MESSAGE {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "too many files to open"));
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let name = pipe.to_ns_name::<GenericNamespaced>()?;
        match LocalSocketStream::connect(name) {
            Ok(mut stream) => {
                stream.write_all(&length.to_le_bytes())?;
                stream.write_all(&bytes)?;
                let mut ack = [0];
                stream.read_exact(&mut ack)?;
                return if ack[0] == 1 { Ok(()) } else { Err(io::Error::new(io::ErrorKind::InvalidData, "the open-file request was rejected")) };
            }
            Err(error) if Instant::now() < deadline => {
                let _ = error;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(error) => return Err(io::Error::new(error.kind(), format!("could not reach the running Carmine window: {error}"))),
        }
    }
}

fn read_launch(stream: &mut impl Read) -> io::Result<Launch> {
    let mut size = [0_u8; 4];
    stream.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size) as usize;
    if size == 0 || size > MAX_MESSAGE {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid open-file message size"));
    }
    let mut bytes = vec![0_u8; size];
    stream.read_exact(&mut bytes)?;
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_launch_reaches_the_existing_window() {
        let directory = std::env::temp_dir().join(format!("carmine-instance-{}-{:?}", std::process::id(), std::thread::current().id()));
        let request = Launch { files: vec!["form.pdf".into()], create_images: false, options: vec![("zoom".into(), "125".into())] };
        let Start::Primary(primary) = start_in(&directory, &request).expect("first launch") else { panic!("first launch was forwarded") };
        assert!(matches!(start_in(&directory, &request).expect("second launch"), Start::Forwarded));
        let received = primary.incoming.recv_timeout(Duration::from_secs(5)).expect("handoff");
        assert_eq!(received.create_images, request.create_images);
        assert_eq!(received.options, request.options);
        assert!(received.files.first().is_some_and(|file| Path::new(file).is_absolute()));
        drop(primary);
        let _ = std::fs::remove_dir_all(&directory);
    }
}
