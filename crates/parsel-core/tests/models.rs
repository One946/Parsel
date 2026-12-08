//! Models (#14, #27): the catalog, the models folder, and the download
//! against a local HTTP server, as #18 asks: Range and 206, 200 instead of
//! 206, wrong hash, not enough space, resuming a `.part`.

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};

use parsel_core::models::download::{DownloadError, Hooks, SPACE_MARGIN, download};
use parsel_core::models::{self, CATALOG, Model, OnDisk};
use parsel_core::settings;
use sha2::{Digest, Sha256};

// --- Local server ----------------------------------------------------------

/// How the server answers one request.
#[derive(Clone)]
struct Reply {
    body: Vec<u8>,
    /// Answer a Range request with 206 (`true`) or the whole body with 200.
    ranges: bool,
    /// Close the connection after this many body bytes.
    cut_after: Option<usize>,
}

/// Serves one [`Reply`] per request, in order (the last one repeats), and
/// records each request's Range header.
struct Server {
    url: String,
    ranges: Arc<Mutex<Vec<Option<String>>>>,
}

fn serve(replies: Vec<Reply>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/model.gguf", listener.local_addr().unwrap());
    let ranges = Arc::new(Mutex::new(Vec::new()));
    let seen = ranges.clone();
    std::thread::spawn(move || {
        let mut replies = VecDeque::from(replies);
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut range = None;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("range")
                {
                    range = Some(value.trim().to_owned());
                }
            }
            seen.lock().unwrap().push(range.clone());
            let reply = if replies.len() > 1 {
                replies.pop_front().unwrap()
            } else {
                replies[0].clone()
            };
            let from = range
                .as_deref()
                .filter(|_| reply.ranges)
                .and_then(|r| r.strip_prefix("bytes="))
                .and_then(|r| r.trim_end_matches('-').parse::<usize>().ok());
            let total = reply.body.len();
            let (head, body) = match from {
                Some(from) => (
                    format!(
                        "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{}/{total}\r\nContent-Length: {}\r\n",
                        total - 1,
                        total - from
                    ),
                    &reply.body[from..],
                ),
                None => (
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\n"),
                    &reply.body[..],
                ),
            };
            let body = &body[..reply.cut_after.unwrap_or(body.len()).min(body.len())];
            let _ = stream.write_all(format!("{head}Connection: close\r\n\r\n").as_bytes());
            let _ = stream.write_all(body);
        }
    });
    Server { url, ranges }
}

fn ok(body: &[u8]) -> Reply {
    Reply {
        body: body.to_vec(),
        ranges: true,
        cut_after: None,
    }
}

// --- Helpers ---------------------------------------------------------------

/// 1 MB that is not all zeros, so a wrong offset shows in the hash.
fn content() -> Vec<u8> {
    (0..1024 * 1024u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect()
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A catalog entry for `content`.
fn model(content: &[u8]) -> Model {
    Model {
        id: "test",
        name: "test",
        repo: "test/test",
        revision: "0",
        file: "test.gguf",
        size: content.len() as u64,
        sha256: Box::leak(sha256(content).into_boxed_str()),
        license: "MIT",
    }
}

struct Fake {
    free: u64,
    /// Cancel once this many bytes are in.
    cancel_at: Option<u64>,
    done: u64,
    reports: usize,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            free: u64::MAX,
            cancel_at: None,
            done: 0,
            reports: 0,
        }
    }
}

impl Hooks for Fake {
    fn cancelled(&self) -> bool {
        self.cancel_at.is_some_and(|at| self.done >= at)
    }
    fn progress(&mut self, done: u64) {
        self.done = done;
        self.reports += 1;
    }
    fn free_space(&self, _dir: &Path) -> std::io::Result<u64> {
        Ok(self.free)
    }
}

fn ranges(server: &Server) -> Vec<Option<String>> {
    server.ranges.lock().unwrap().clone()
}

// --- Download --------------------------------------------------------------

#[test]
fn downloads_verifies_and_marks_a_model() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    let server = serve(vec![ok(&body)]);
    let mut hooks = Fake::default();

    download(&m, &server.url, dir.path(), &mut hooks).unwrap();

    assert_eq!(std::fs::read(models::path(dir.path(), &m)).unwrap(), body);
    assert!(!models::part_path(dir.path(), &m).exists());
    assert_eq!(models::scan(dir.path(), &m), OnDisk::Ready);
    assert_eq!(hooks.done, m.size);
    assert!(hooks.reports > 2, "progress is reported along the way");
    assert_eq!(ranges(&server), vec![None]);
}

#[test]
fn resumes_a_part_with_a_range_request() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    std::fs::write(models::part_path(dir.path(), &m), &body[..300_000]).unwrap();
    assert_eq!(models::scan(dir.path(), &m), OnDisk::Partial(300_000));
    let server = serve(vec![ok(&body)]);

    download(&m, &server.url, dir.path(), &mut Fake::default()).unwrap();

    assert_eq!(ranges(&server), vec![Some("bytes=300000-".into())]);
    assert_eq!(std::fs::read(models::path(dir.path(), &m)).unwrap(), body);
    assert_eq!(models::scan(dir.path(), &m), OnDisk::Ready);
}

#[test]
fn a_200_instead_of_206_starts_over() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    // A part that is not even a prefix of the file: if it were kept, the
    // hash could not match.
    std::fs::write(models::part_path(dir.path(), &m), vec![0xAA; 300_000]).unwrap();
    let server = serve(vec![Reply {
        ranges: false,
        ..ok(&body)
    }]);

    download(&m, &server.url, dir.path(), &mut Fake::default()).unwrap();

    assert_eq!(ranges(&server), vec![Some("bytes=300000-".into())]);
    assert_eq!(std::fs::read(models::path(dir.path(), &m)).unwrap(), body);
}

#[test]
fn a_wrong_hash_is_retried_once_then_fails() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    let mut wrong = body.clone();
    wrong[1000] ^= 0xFF;
    let server = serve(vec![ok(&wrong)]);

    let err = download(&m, &server.url, dir.path(), &mut Fake::default()).unwrap_err();

    assert!(matches!(err, DownloadError::HashMismatch), "{err}");
    assert_eq!(ranges(&server).len(), 2, "one retry");
    assert_eq!(models::scan(dir.path(), &m), OnDisk::Missing);
}

#[test]
fn a_wrong_hash_then_a_good_download_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    let mut wrong = body.clone();
    wrong[0] ^= 0xFF;
    let server = serve(vec![ok(&wrong), ok(&body)]);

    download(&m, &server.url, dir.path(), &mut Fake::default()).unwrap();

    assert_eq!(
        ranges(&server),
        vec![None, None],
        "the retry starts from zero"
    );
    assert_eq!(models::scan(dir.path(), &m), OnDisk::Ready);
}

#[test]
fn not_enough_space_does_not_start() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    let server = serve(vec![ok(&body)]);
    let mut hooks = Fake {
        free: m.size + SPACE_MARGIN - 1,
        ..Default::default()
    };

    let err = download(&m, &server.url, dir.path(), &mut hooks).unwrap_err();

    match err {
        DownloadError::NoSpace { needed, available } => {
            assert_eq!(needed, m.size + SPACE_MARGIN);
            assert_eq!(available, m.size + SPACE_MARGIN - 1);
        }
        other => panic!("expected NoSpace, got {other}"),
    }
    assert!(ranges(&server).is_empty(), "no request");
    assert_eq!(models::scan(dir.path(), &m), OnDisk::Missing);
}

#[test]
fn space_counts_only_what_is_left_to_download() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    std::fs::write(models::part_path(dir.path(), &m), &body[..400_000]).unwrap();
    let server = serve(vec![ok(&body)]);
    let mut hooks = Fake {
        free: m.size - 400_000 + SPACE_MARGIN,
        ..Default::default()
    };

    download(&m, &server.url, dir.path(), &mut hooks).unwrap();
}

#[test]
fn an_interrupted_download_keeps_its_part_and_resumes() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    let server = serve(vec![
        Reply {
            cut_after: Some(500_000),
            ..ok(&body)
        },
        ok(&body),
    ]);

    let err = download(&m, &server.url, dir.path(), &mut Fake::default()).unwrap_err();
    assert!(matches!(err, DownloadError::Network(_)), "{err}");
    let OnDisk::Partial(have) = models::scan(dir.path(), &m) else {
        panic!("the part must stay");
    };
    assert!(have > 0 && have <= 500_000, "{have}");

    // As after reopening the app: Riprendi.
    download(&m, &server.url, dir.path(), &mut Fake::default()).unwrap();
    assert_eq!(ranges(&server)[1], Some(format!("bytes={have}-")));
    assert_eq!(std::fs::read(models::path(dir.path(), &m)).unwrap(), body);
}

#[test]
fn cancelling_deletes_the_part() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    let server = serve(vec![ok(&body)]);
    let mut hooks = Fake {
        cancel_at: Some(1),
        ..Default::default()
    };

    let err = download(&m, &server.url, dir.path(), &mut hooks).unwrap_err();

    assert!(matches!(err, DownloadError::Cancelled), "{err}");
    assert_eq!(models::scan(dir.path(), &m), OnDisk::Missing);
}

#[test]
fn an_http_error_keeps_the_part() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    std::fs::write(models::part_path(dir.path(), &m), &body[..1000]).unwrap();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/model.gguf", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        while reader.read_line(&mut line).unwrap() > 2 {
            line.clear();
        }
        let _ = stream
            .write_all(b"HTTP/1.1 503 Busy\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    });

    let err = download(&m, &url, dir.path(), &mut Fake::default()).unwrap_err();
    assert!(matches!(err, DownloadError::Http(503)), "{err}");
    assert_eq!(models::scan(dir.path(), &m), OnDisk::Partial(1000));
}

#[test]
fn no_server_is_a_network_error() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    // Bound then dropped: nothing listens there.
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let url = format!("http://127.0.0.1:{port}/model.gguf");

    let err = download(&m, &url, dir.path(), &mut Fake::default()).unwrap_err();
    assert!(matches!(err, DownloadError::Network(_)), "{err}");
}

// --- Models folder ---------------------------------------------------------

#[test]
fn a_file_put_by_hand_is_accepted_once_its_hash_matches() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    std::fs::write(models::path(dir.path(), &m), &body).unwrap();
    assert_eq!(models::scan(dir.path(), &m), OnDisk::Unverified);

    assert!(models::verify(dir.path(), &m).unwrap());
    assert_eq!(models::scan(dir.path(), &m), OnDisk::Ready);
}

#[test]
fn a_file_put_by_hand_with_another_hash_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    let mut other = body.clone();
    other[42] ^= 1;
    std::fs::write(models::path(dir.path(), &m), &other).unwrap();

    assert!(!models::verify(dir.path(), &m).unwrap());
    assert_eq!(models::scan(dir.path(), &m), OnDisk::Unverified);
}

#[test]
fn a_file_of_the_wrong_size_is_corrupt() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    std::fs::write(models::path(dir.path(), &m), &body[..10]).unwrap();
    assert_eq!(models::scan(dir.path(), &m), OnDisk::Corrupt);
}

#[test]
fn delete_removes_the_model_its_marker_and_its_part() {
    let dir = tempfile::tempdir().unwrap();
    let body = content();
    let m = model(&body);
    std::fs::write(models::path(dir.path(), &m), &body).unwrap();
    models::verify(dir.path(), &m).unwrap();
    std::fs::write(models::part_path(dir.path(), &m), b"x").unwrap();

    models::delete(dir.path(), &m).unwrap();

    assert_eq!(models::scan(dir.path(), &m), OnDisk::Missing);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    // Deleting nothing is fine.
    models::delete(dir.path(), &m).unwrap();
}

// --- Catalog ---------------------------------------------------------------

#[test]
fn the_catalog_is_that_of_14() {
    let ids: Vec<_> = CATALOG.iter().map(|m| m.id).collect();
    assert_eq!(
        ids,
        [
            "whisper-large-v3-turbo-q8_0",
            "whisper-large-v3-turbo-q5_k_m",
            "whisper-small-q5_k_m",
            "whisper-base-q5_k_m",
        ]
    );
    assert_eq!(models::DEFAULT, settings::DEFAULT_MODEL);
    assert!(models::find(models::DEFAULT).is_some());
    assert!(models::find(models::CPU_DEFAULT).is_some());
    for m in CATALOG {
        assert_eq!(m.sha256.len(), 64, "{}", m.id);
        assert!(
            m.sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        assert_eq!(m.revision.len(), 40, "{}: a pinned commit", m.id);
        assert!(
            m.url()
                .ends_with(&format!("/resolve/{}/{}", m.revision, m.file))
        );
    }
}

#[test]
fn the_language_identifier_is_pinned_but_not_a_motore_choice() {
    let m = &models::LANGID;
    assert_eq!(m.sha256.len(), 64);
    assert_eq!(m.revision.len(), 40);
    assert!(
        models::find(m.id).is_none(),
        "not selectable as model.active"
    );
    assert!(CATALOG.iter().all(|c| c.file != m.file));
}
