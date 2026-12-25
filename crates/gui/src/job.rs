use eframe::egui;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;
use zip_names::{ArchiveFormat, ExtractOptions, ExtractionPlan, detect_format, extract_archive};

pub struct Request {
    pub path: PathBuf,
    pub destination: PathBuf,
    pub encoding: Option<&'static str>,
    pub password: Zeroizing<String>,
    pub filter_metadata: bool,
    pub collapse_duplicate_dirs: bool,
    pub preview: bool,
    pub selected_paths: Option<Vec<PathBuf>>,
}

#[derive(Debug)]
pub enum Outcome {
    Done(ArchiveFormat, ExtractionPlan),
    PasswordRequired(ArchiveFormat),
    Cancelled,
    Error(String),
}

#[derive(Default)]
struct State {
    done: AtomicU64,
    total: AtomicU64,
    cancelled: AtomicBool,
}

pub struct Job {
    state: Arc<State>,
    started: Instant,
    result: Option<Receiver<Outcome>>,
}

impl Job {
    pub fn start(request: Request, ctx: egui::Context) -> Self {
        Self::spawn(ctx, move |state, ctx| run(request, state, ctx))
    }

    fn spawn(
        ctx: egui::Context,
        task: impl FnOnce(&State, &egui::Context) -> Outcome + Send + 'static,
    ) -> Self {
        let state = Arc::new(State::default());
        let worker = Arc::clone(&state);
        let (tx, rx) = mpsc::sync_channel(1);
        let wake = ctx.clone();
        let sender = tx.clone();
        let spawn = thread::Builder::new()
            .name("archive".into())
            .spawn(move || {
                let outcome =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| task(&worker, &wake)))
                        .unwrap_or_else(|_| Outcome::Error("后台任务异常终止".into()));
                let _ = sender.send(outcome);
                wake.request_repaint();
            });
        if let Err(err) = spawn {
            let _ = tx.send(Outcome::Error(format!("无法启动后台任务：{err}")));
            ctx.request_repaint();
        }
        Self {
            state,
            started: Instant::now(),
            result: Some(rx),
        }
    }

    #[cfg(test)]
    pub(super) fn paused_for_cancel_test(ctx: egui::Context) -> Self {
        Self::spawn(ctx, |state, _| {
            state.total.store(1024, Ordering::Relaxed);
            state.done.store(512, Ordering::Release);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !state.cancelled.load(Ordering::Relaxed) {
                if Instant::now() > deadline {
                    return Outcome::Error("取消超时".into());
                }
                thread::sleep(Duration::from_millis(2));
            }
            Outcome::Cancelled
        })
    }

    pub fn progress(&self) -> (u64, u64) {
        // The total is fixed once copying starts. Read done first to observe its total.
        let done = self.state.done.load(Ordering::Acquire);
        (done, self.state.total.load(Ordering::Relaxed))
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn cancel(&self) {
        self.state.cancelled.store(true, Ordering::Relaxed);
    }

    pub fn poll(&mut self) -> Option<Outcome> {
        let outcome = match self.result.as_ref()?.try_recv() {
            Ok(outcome) => outcome,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Outcome::Error("后台任务意外断开".into()),
        };
        self.result = None;
        Some(outcome)
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn run(request: Request, state: &State, ctx: &egui::Context) -> Outcome {
    if state.cancelled.load(Ordering::Relaxed) {
        return Outcome::Cancelled;
    }
    let format = match detect_format(&request.path) {
        Ok(format) => format,
        Err(err) => return Outcome::Error(format!("{err:#}")),
    };
    let options = ExtractOptions {
        encoding: if format == ArchiveFormat::Zip {
            request.encoding
        } else {
            None
        },
        filter_metadata: request.filter_metadata,
        collapse_duplicate_dirs: request.collapse_duplicate_dirs,
        password: (!request.password.is_empty()).then_some(request.password.as_bytes()),
        dry_run: request.preview,
        selected_paths: request.selected_paths,
        // Allow large desktop multi-volume archives (e.g. 50+ GiB split RAR/7z).
        max_bytes: 256 << 30,
        max_entries: 500_000,
        ..Default::default()
    };
    let mut last_frame = Instant::now();
    let mut cancelled = false;
    let result = extract_archive(
        &request.path,
        &request.destination,
        &options,
        |done, total| {
            if state.cancelled.load(Ordering::Relaxed) {
                cancelled = true;
                return false;
            }
            state.total.store(total, Ordering::Relaxed);
            state.done.store(done, Ordering::Release);
            if last_frame.elapsed() >= Duration::from_millis(33) {
                ctx.request_repaint();
                last_frame = Instant::now();
            }
            true
        },
    );
    match result {
        Ok(plan) => Outcome::Done(format, plan),
        Err(_) if cancelled => Outcome::Cancelled,
        // Only a locked header needs the GUI's unlock flow. The generic 7z/RAR
        // header error also covers corruption, so match core's specific cause.
        Err(err)
            if matches!(format, ArchiveFormat::SevenZ | ArchiveFormat::Rar)
                && options.password.is_none()
                && err.is::<zip_names::HeaderPasswordRequired>() =>
        {
            Outcome::PasswordRequired(format)
        }
        Err(err) => Outcome::Error(format!("{err:#}")),
    }
}

#[cfg(all(test, any(target_os = "linux", target_vendor = "apple")))]
mod tests {
    use super::*;
    use sevenz_rust2::{
        ArchiveEntry, ArchiveWriter, EncoderMethod, encoder_options::AesEncoderOptions,
    };
    use std::{fs, io::Write, path::Path};
    use zip::{ZipWriter, write::SimpleFileOptions};

    fn sandbox() -> tempfile::TempDir {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        fs::create_dir_all(&target).unwrap();
        tempfile::tempdir_in(target.canonicalize().unwrap()).unwrap()
    }

    fn request(path: &Path, preview: bool, password: &str) -> Request {
        Request {
            path: path.to_owned(),
            destination: path.parent().unwrap().join("out"),
            encoding: None,
            filter_metadata: true,
            collapse_duplicate_dirs: false,
            password: Zeroizing::new(password.to_owned()),
            selected_paths: None,
            preview,
        }
    }

    fn wait(job: &mut Job) -> Outcome {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Some(outcome) = job.poll() {
                assert!(job.poll().is_none());
                return outcome;
            }
            assert!(Instant::now() < deadline, "worker timed out");
            thread::sleep(Duration::from_millis(2));
        }
    }

    fn execute(request: Request) -> Outcome {
        wait(&mut Job::start(request, egui::Context::default()))
    }

    fn zip_file(path: &Path, encrypted: bool) {
        let mut writer = ZipWriter::new(fs::File::create(path).unwrap());
        let mut options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        if encrypted {
            options = options.with_aes_encryption(zip::AesMode::Aes256, "secret");
        }
        writer.start_file("name.txt", options).unwrap();
        writer.write_all(&vec![42; 150_000]).unwrap();
        writer.finish().unwrap();
    }

    #[test]
    fn zip_preview_and_extract_report_bytes() {
        let tmp = sandbox();
        let path = tmp.path().join("archive.bin");
        zip_file(&path, false);
        let mut job = Job::start(request(&path, true, ""), egui::Context::default());
        assert!(matches!(
            wait(&mut job),
            Outcome::Done(ArchiveFormat::Zip, _)
        ));
        assert_eq!(job.progress(), (0, 150_000));
        assert!(!tmp.path().join("out").exists());
        let mut job = Job::start(request(&path, false, ""), egui::Context::default());
        assert!(matches!(
            wait(&mut job),
            Outcome::Done(ArchiveFormat::Zip, _)
        ));
        assert_eq!(job.progress(), (150_000, 150_000));
        assert_eq!(
            fs::read(tmp.path().join("out/name.txt")).unwrap(),
            vec![42; 150_000]
        );
    }

    #[test]
    fn switching_encoding_redecodes_zip_names() {
        let tmp = sandbox();
        let path = tmp.path().join("names.zip");
        zip_file(&path, false);
        let mut bytes = fs::read(&path).unwrap();
        for offset in [
            30,
            bytes.windows(4).position(|s| s == b"PK\x01\x02").unwrap() + 46,
        ] {
            bytes[offset..offset + 4].copy_from_slice(b"\xd6\xd0\xce\xc4");
        }
        fs::write(&path, bytes).unwrap();
        for (encoding, name) in [("GBK", "中文.txt"), ("windows-1252", "ÖÐÎÄ.txt")] {
            let mut req = request(&path, true, "");
            req.encoding = Some(encoding);
            let Outcome::Done(ArchiveFormat::Zip, plan) = execute(req) else {
                panic!("preview failed for {encoding}")
            };
            assert_eq!(plan.encoding, encoding);
            assert_eq!(plan.paths, [PathBuf::from(name)]);
        }
    }

    #[test]
    fn encrypted_zip_previews_without_password_and_allows_retry() {
        let tmp = sandbox();
        let path = tmp.path().join("locked.zip");
        zip_file(&path, true);
        assert!(
            matches!(execute(request(&path, true, "")), Outcome::Done(ArchiveFormat::Zip, plan) if plan.encrypted == 1)
        );
        for password in ["", "wrong"] {
            assert!(matches!(
                execute(request(&path, false, password)),
                Outcome::Error(_)
            ));
        }
        assert!(matches!(
            execute(request(&path, false, "secret")),
            Outcome::Done(ArchiveFormat::Zip, _)
        ));
    }

    #[test]
    fn seven_z_only_requires_preview_password_for_encrypted_headers() {
        for header in [false, true] {
            let tmp = sandbox();
            let path = tmp.path().join("locked.7z");
            let mut writer = ArchiveWriter::create(&path).unwrap();
            writer.set_content_methods(vec![
                AesEncoderOptions::new("secret".into()).into(),
                EncoderMethod::LZMA2.into(),
            ]);
            writer.set_encrypt_header(header);
            writer
                .push_archive_entry(ArchiveEntry::new_file("payload"), Some(&b"data"[..]))
                .unwrap();
            writer.finish().unwrap();
            if header {
                let outcome = execute(request(&path, true, ""));
                assert!(
                    matches!(outcome, Outcome::PasswordRequired(ArchiveFormat::SevenZ)),
                    "{outcome:?}"
                );
                assert!(matches!(
                    execute(request(&path, true, "wrong")),
                    Outcome::Error(_)
                ));
            }
            let password = if header { "secret" } else { "" };
            assert!(
                matches!(execute(request(&path, true, password)), Outcome::Done(ArchiveFormat::SevenZ, plan) if plan.encrypted == 1)
            );
            assert!(!tmp.path().join("out").exists());
        }
    }

    #[test]
    fn broken_header_is_not_a_password_prompt() {
        let tmp = sandbox();
        let path = tmp.path().join("broken.7z");
        fs::write(&path, b"7z\xbc\xaf\x27\x1c").unwrap();
        assert!(
            matches!(execute(request(&path, true, "")), Outcome::Error(message) if !message.is_empty())
        );
    }

    #[test]
    fn poll_does_not_wait_and_cancel_and_drop_signal_the_worker() {
        let tmp = sandbox();
        let path = tmp.path().join("cancel.zip");
        zip_file(&path, false);
        for drop_job in [false, true] {
            let req = request(&path, false, "");
            let (release, gate) = mpsc::channel();
            let (tx, rx) = mpsc::channel();
            let mut job = Job::spawn(egui::Context::default(), move |state, ctx| {
                gate.recv_timeout(Duration::from_secs(5)).unwrap();
                let outcome = run(req, state, ctx);
                tx.send(matches!(outcome, Outcome::Cancelled)).unwrap();
                outcome
            });
            assert!(job.poll().is_none());
            if drop_job {
                drop(job);
                release.send(()).unwrap();
            } else {
                job.cancel();
                release.send(()).unwrap();
                assert!(matches!(wait(&mut job), Outcome::Cancelled));
            }
            assert!(rx.recv_timeout(Duration::from_secs(5)).unwrap());
            assert!(!tmp.path().join("out").exists());
        }
    }
}
