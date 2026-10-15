//! Version 1 local reading bridge. Only the current user's socket directory is accessible.
#[cfg(unix)]
use crate::state::AppRuntime;
#[cfg(unix)]
use polarbear_vocab_domain::ReadingCapture;
#[cfg(unix)]
use serde::Deserialize;
#[cfg(unix)]
use serde_json::{Value, json};
#[cfg(unix)]
use tauri::Manager;

#[cfg(unix)]
pub const MAX_REQUEST_BYTES: u64 = 32 * 1024;

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    version: u32,
    operation: Operation,
}

#[cfg(unix)]
#[derive(Deserialize)]
#[serde(
    tag = "method",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Operation {
    Lookup { query: String },
    Save { capture: ReadingCapture },
    Remove { sense_uid: String },
    Speak { text: String },
}

#[cfg(unix)]
fn handle(runtime: &AppRuntime, request: Request) -> Value {
    if request.version != 1 {
        return json!({"error": "unsupportedVersion"});
    }
    let result = match request.operation {
        Operation::Lookup { query } => runtime.reading.lookup(&query).map(|entries| json!(entries)),
        Operation::Save { capture } => runtime.reading.save(&capture).map(|record| json!(record)),
        Operation::Remove { sense_uid } => runtime.reading.remove(&sense_uid).map(|()| Value::Null),
        Operation::Speak { text } => runtime
            .speech
            .speak(&polarbear_vocab_domain::SpeakRequest {
                text,
                locale: Some("en-US".into()),
                rate: None,
                voice: None,
            })
            .map(|()| Value::Null),
    };
    match result {
        Ok(result) => json!({"version": 1, "result": result}),
        Err(polarbear_vocab_application::ApplicationError::InvalidInput(_)) => {
            json!({"error": "invalidInput"})
        }
        Err(polarbear_vocab_application::ApplicationError::NotFound(_)) => {
            json!({"error": "notFound"})
        }
        Err(_) => json!({"error": "operationFailed"}),
    }
}

#[cfg(unix)]
mod local {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::{
        fs::{DirBuilderExt, FileTypeExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    };
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    use std::time::Duration;

    pub struct BridgeLifetime(Arc<AtomicBool>);
    impl Drop for BridgeLifetime {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    pub fn start(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
        let directory = app.path().app_data_dir()?.join("reading");
        if !directory.exists() {
            std::fs::DirBuilder::new().mode(0o700).create(&directory)?;
        }
        if std::fs::symlink_metadata(&directory)?
            .file_type()
            .is_symlink()
        {
            return Err("reading bridge directory cannot be a symbolic link".into());
        }
        std::fs::set_permissions(&directory, std::fs::Permissions::from_mode(0o700))?;
        let path = directory.join("v1.sock");
        if let Ok(metadata) = std::fs::symlink_metadata(&path) {
            if !metadata.file_type().is_socket() {
                return Err("invalid reading socket".into());
            }
            if UnixStream::connect(&path).is_ok() {
                return Ok(());
            }
            std::fs::remove_file(&path)?;
        }
        let listener = UnixListener::bind(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        app.manage(BridgeLifetime(stop.clone()));
        let handle = app.handle().clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        let _ = serve(&handle, stream);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    Err(_) => break,
                }
            }
            let _ = std::fs::remove_file(path);
        });
        Ok(())
    }

    fn serve(app: &tauri::AppHandle, mut stream: UnixStream) -> std::io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let mut bytes = Vec::new();
        BufReader::new((&stream).take(MAX_REQUEST_BYTES + 1)).read_until(b'\n', &mut bytes)?;
        let reply = if bytes.len() as u64 > MAX_REQUEST_BYTES || bytes.last() != Some(&b'\n') {
            json!({"error": "invalidInput"})
        } else {
            match serde_json::from_slice::<Request>(&bytes) {
                Ok(request) => {
                    let saving = matches!(
                        &request.operation,
                        Operation::Save { .. } | Operation::Remove { .. }
                    );
                    let reply = handle(&app.state::<AppRuntime>(), request);
                    if saving && reply.get("result").is_some() {
                        use tauri::Emitter;
                        let _ = app.emit("vocabulary-changed", ());
                    }
                    reply
                }
                Err(_) => json!({"error": "invalidInput"}),
            }
        };
        serde_json::to_writer(&mut stream, &reply)?;
        stream.write_all(b"\n")?;
        Ok(())
    }
}

pub fn start(_app: &tauri::App) {
    #[cfg(unix)]
    if local::start(_app).is_err() {
        eprintln!("reading bridge could not start; vocabulary remains available in the app");
    }
}
