use std::io::{Read, Write};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use suppaftp::types::FileType;
use suppaftp::{NativeTlsConnector, NativeTlsFtpStream};

use crate::core::queue::DownloadJob;

pub use super::ftp_url::is_ftp;
use super::ftp_url::Target;
use super::job::{part_path, parts_dir, unique_target, RateLimiter};
use super::{
    cancelled_cleanup, emit, emit_state, fail, throttle_global, Control, EngineState, Event,
};

const CHUNK: usize = 64 * 1024;
const TICK: Duration = Duration::from_millis(250);
const PAUSE_POLL: Duration = Duration::from_millis(100);

/// Plain FTP keeps the same stream type as FTPS so the transfer loop has
/// one code path; without AUTH TLS it simply never leaves plaintext.
fn connect(target: &Target) -> Result<NativeTlsFtpStream, String> {
    if !target.secure {
        return NativeTlsFtpStream::connect(target.address.as_str()).map_err(|err| err.to_string());
    }
    let tls =
        suppaftp::native_tls::TlsConnector::new().map_err(|err| format!("tls setup: {err}"))?;
    let connector = NativeTlsConnector::from(tls);
    if target.implicit {
        NativeTlsFtpStream::connect_secure_implicit(
            target.address.as_str(),
            connector,
            &target.host,
        )
        .map_err(|err| err.to_string())
    } else {
        NativeTlsFtpStream::connect(target.address.as_str())
            .map_err(|err| err.to_string())?
            .into_secure(connector, &target.host)
            .map_err(|err| err.to_string())
    }
}

pub(super) fn run(job: DownloadJob, control: Arc<Control>, tx: Sender<Event>) {
    let Some(target) = Target::parse(&job.url) else {
        fail(&tx, &job.id, "not a usable ftp:// url".to_string());
        return;
    };

    let parts = parts_dir(&job.folder, &job.id);
    if let Err(err) = std::fs::create_dir_all(&parts) {
        fail(
            &tx,
            &job.id,
            format!("cannot create {}: {err}", parts.display()),
        );
        return;
    }
    let part = part_path(&job.folder, &job.id);

    emit_state(&tx, &job.id, EngineState::Running);
    let mut stream = match connect(&target) {
        Ok(stream) => stream,
        Err(err) => {
            fail(&tx, &job.id, format!("ftp connect: {err}"));
            return;
        }
    };
    if let Err(err) = stream.login(&target.user, &target.password) {
        fail(&tx, &job.id, format!("ftp login: {err}"));
        return;
    }
    let _ = stream.transfer_type(FileType::Binary);
    let total = stream.size(target.path.as_str()).unwrap_or(0) as u64;

    let mut file = match std::fs::File::create(&part) {
        Ok(file) => file,
        Err(err) => {
            fail(&tx, &job.id, format!("open part: {err}"));
            return;
        }
    };
    let mut transfer = match stream.retr_as_stream(target.path.as_str()) {
        Ok(transfer) => transfer,
        Err(err) => {
            fail(&tx, &job.id, format!("ftp retrieve: {err}"));
            return;
        }
    };

    let job_limiter =
        (job.speed_limit_kbps > 0).then(|| Mutex::new(RateLimiter::new(job.speed_limit_kbps)));
    let mut buf = vec![0u8; CHUNK];
    let mut received = 0u64;
    let mut last_tick = Instant::now();
    let mut last_bytes = 0u64;

    loop {
        if control.cancelled() {
            drop(transfer);
            drop(file);
            cancelled_cleanup(&tx, &job.id, &parts);
            return;
        }
        if control.paused() {
            emit_state(&tx, &job.id, EngineState::Paused);
            while control.paused() && !control.cancelled() {
                thread::sleep(PAUSE_POLL);
            }
            if control.cancelled() {
                drop(transfer);
                drop(file);
                cancelled_cleanup(&tx, &job.id, &parts);
                return;
            }
            emit_state(&tx, &job.id, EngineState::Running);
            last_tick = Instant::now();
            last_bytes = received;
            continue;
        }

        let n = match transfer.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(err) => {
                fail(&tx, &job.id, format!("ftp read: {err}"));
                return;
            }
        };
        if let Err(err) = file.write_all(&buf[..n]) {
            fail(&tx, &job.id, format!("write: {err}"));
            return;
        }
        received += n as u64;
        match &job_limiter {
            Some(limiter) => limiter
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .throttle(n as u64),
            None => throttle_global(n as u64),
        }

        if last_tick.elapsed() >= TICK {
            let elapsed = last_tick.elapsed().as_secs_f64();
            let speed = ((received - last_bytes) as f64 / elapsed) as u64;
            emit(
                &tx,
                Event::Progress {
                    id: job.id.clone(),
                    received,
                    total,
                    speed_bps: speed,
                },
            );
            last_tick = Instant::now();
            last_bytes = received;
        }
    }

    let _ = file.flush();
    drop(file);
    if let Err(err) = transfer.finish() {
        fail(&tx, &job.id, format!("ftp: {err}"));
        return;
    }
    let _ = stream.quit();

    if total > 0 && received < total {
        fail(
            &tx,
            &job.id,
            format!("connection ended early ({received}/{total})"),
        );
        return;
    }

    let target_path = unique_target(&job.folder, &job.filename);
    if let Err(err) = std::fs::rename(&part, &target_path) {
        fail(&tx, &job.id, format!("finalize: {err}"));
        return;
    }
    let _ = std::fs::remove_dir_all(&parts);
    emit(
        &tx,
        Event::Progress {
            id: job.id.clone(),
            received,
            total,
            speed_bps: 0,
        },
    );
    emit_state(&tx, &job.id, EngineState::Done);
}
