//! A file over HTTP(S) ([`get`], [`get_reporting`]): the games' content (`contents.rs`) and the dummy's network
//! (`screens/practice/weights.rs`). reqwest's, async, the same call everywhere: hyper and rustls (ring) on the
//! desktop and a phone, the browser's `fetch` there. Await it where tokio's context is (on the desktop
//! the app's window's thread, the program running under tokio: saito-threads' `off_thread`); dropping it cancels
//! the request.
//!
//! Natively a request gives up on a server that doesn't answer: [`CONNECT_WAIT`] to connect, [`READ_WAIT`] with
//! nothing heard. Without them a connection whose packets go nowhere waits out the system's own retries (two
//! minutes a request on Android), and the loading screen with it. (The browser's `fetch` has its own.)

#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;
use std::sync::OnceLock;

/// How long a connection may take to be made (the name looked up, TCP, TLS), and a response may go without a byte,
/// before the request fails.
#[cfg(not(target_arch = "wasm32"))]
pub const CONNECT_WAIT: Duration = Duration::from_secs(10);
#[cfg(not(target_arch = "wasm32"))]
pub const READ_WAIT: Duration = Duration::from_secs(30);

/// GET `url`, at most `limit` bytes of it: the body, or why there is none (no connection, a status other than a
/// success, a body over `limit`).
pub async fn get(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let url = url.to_string();
        run_off_ui(async move {
            let client = download_client().await?;
            get_with(&client, &url, limit, |_| {}).await
        })
        .await
    }
    #[cfg(target_arch = "wasm32")]
    get_reporting(url, limit, |_| {}).await
}

/// Fast direct GET with short timeouts, bypassing ordinary HTTP system proxies on native targets.
pub async fn get_direct_fast(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let url = url.to_string();
        run_off_ui(async move {
            let client = direct_fast_client().await?;
            get_with(&client, &url, limit, |_| {}).await
        })
        .await
    }
    #[cfg(target_arch = "wasm32")]
    {
        let client = shared_client()?;
        get_with(&client, url, limit, |_| {}).await
    }
}

/// POST a JSON `body` to `url`, reading at most `limit` bytes of the response body.
pub async fn post_json(url: &str, body: Vec<u8>, limit: u64) -> Result<Vec<u8>, String> {
    let (status, bytes) = post_json_status(url, body, limit).await?;
    if !(200..300).contains(&status) {
        return Err(format!("{url}: {status}"));
    }
    Ok(bytes)
}

/// POST a JSON `body` to `url` and return `(status_code, body_bytes)` for any HTTP status.
pub async fn post_json_status(url: &str, body: Vec<u8>, limit: u64) -> Result<(u16, Vec<u8>), String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let url = url.to_string();
        run_off_ui(async move {
            let client = api_client().await?;
            post_json_with(&client, &url, body, limit).await
        })
        .await
    }
    #[cfg(target_arch = "wasm32")]
    {
        let client = shared_client()?;
        post_json_with(&client, url, body, limit).await
    }
}

async fn post_json_with(client: &reqwest::Client, url: &str, body: Vec<u8>, limit: u64) -> Result<(u16, Vec<u8>), String> {
    use futures_util::StreamExt;
    let said = |e: reqwest::Error| format!("{url}: {e}");
    let response = client
        .post(url)
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body)
        .send()
        .await
        .map_err(said)?;
    let status = response.status().as_u16();
    if response.content_length().is_some_and(|n| n > limit) {
        return Err(format!("{url}: over {limit} bytes"));
    }
    let mut out = Vec::new();
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        out.extend_from_slice(&chunk.map_err(said)?);
        if out.len() as u64 > limit {
            return Err(format!("{url}: over {limit} bytes"));
        }
    }
    Ok((status, out))
}

/// [`get`], telling `progress` how many bytes of the body have come as they come (a download's bar).
pub async fn get_reporting(url: &str, limit: u64, mut progress: impl FnMut(u64)) -> Result<Vec<u8>, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let url = url.to_string();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut handle = AbortOnDrop(tokio::spawn(async move {
            let client = download_client().await?;
            get_with(&client, &url, limit, move |got| {
                let _ = tx.send(got);
            })
            .await
        }));
        while let Some(got) = rx.recv().await {
            progress(got);
        }
        (&mut handle.0).await.map_err(|e| format!("an HTTP task: {e}"))?
    }
    #[cfg(target_arch = "wasm32")]
    {
        let client = shared_client()?;
        get_with(&client, url, limit, progress).await
    }
}

/// [`get_reporting`] by `client`.
async fn get_with(client: &reqwest::Client, url: &str, limit: u64, mut progress: impl FnMut(u64)) -> Result<Vec<u8>, String> {
    use futures_util::StreamExt;
    let said = |e: reqwest::Error| format!("{url}: {e}");
    let response = client.get(url).send().await.map_err(said)?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("{url}: {status}"));
    }
    if response.content_length().is_some_and(|n| n > limit) {
        return Err(format!("{url}: over {limit} bytes"));
    }
    let mut body = Vec::new();
    let mut chunks = response.bytes_stream();
    while let Some(chunk) = chunks.next().await {
        body.extend_from_slice(&chunk.map_err(said)?);
        if body.len() as u64 > limit {
            return Err(format!("{url}: over {limit} bytes"));
        }
        progress(body.len() as u64);
    }
    Ok(body)
}

/// A client giving up on a server after `connect` to connect and `read` with nothing heard ([`CONNECT_WAIT`] and
/// [`READ_WAIT`]), with rustls's ring provider, installed as the process's the first time (reqwest has none of its
/// own here: the tree's rustls is ring's, saito-rtc's too).
#[cfg(not(target_arch = "wasm32"))]
fn client(connect: Duration, read: Duration) -> Result<reqwest::Client, String> {
    install_tls_provider();
    let builder = reqwest::Client::builder().connect_timeout(connect).read_timeout(read);
    builder.build().map_err(|e| format!("an HTTP client: {e}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn direct_client(connect: Duration, read: Duration) -> Result<reqwest::Client, String> {
    install_tls_provider();
    let builder = reqwest::Client::builder().no_proxy().connect_timeout(connect).read_timeout(read);
    builder.build().map_err(|e| format!("an HTTP client: {e}"))
}

#[cfg(not(target_arch = "wasm32"))]
fn install_tls_provider() {
    static PROVIDER: std::sync::Once = std::sync::Once::new();
    // (Err: one is installed already, which serves as well.)
    PROVIDER.call_once(|| drop(rustls::crypto::ring::default_provider().install_default()));
}

#[cfg(not(target_arch = "wasm32"))]
struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

#[cfg(not(target_arch = "wasm32"))]
impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Run an HTTP future on a Tokio background worker thread so TLS certificate verification
/// (`rustls-platform-verifier`), DNS/socket setup, and stream polling never block the Slint UI
/// thread or audio frame loop. Dropping the returned future aborts the background task.
#[cfg(not(target_arch = "wasm32"))]
async fn run_off_ui<T: Send + 'static>(fut: impl std::future::Future<Output = Result<T, String>> + Send + 'static) -> Result<T, String> {
    let mut handle = AbortOnDrop(tokio::spawn(fut));
    (&mut handle.0).await.map_err(|e| format!("an HTTP task: {e}"))?
}

/// Initialize and cache a native HTTP client off the UI thread so loading system root certificates
/// never stalls frames or audio playback, and subsequent requests reuse TLS config and connection pools.
#[cfg(not(target_arch = "wasm32"))]
async fn cached_client(slot: &'static OnceLock<reqwest::Client>, build: fn() -> Result<reqwest::Client, String>) -> Result<reqwest::Client, String> {
    if let Some(c) = slot.get() {
        return Ok(c.clone());
    }
    let built = tokio::task::spawn_blocking(build)
        .await
        .map_err(|e| format!("an HTTP client task: {e}"))??;
    Ok(slot.get_or_init(|| built).clone())
}

#[cfg(not(target_arch = "wasm32"))]
async fn api_client() -> Result<reqwest::Client, String> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    cached_client(&CLIENT, || client(Duration::from_secs(5), Duration::from_secs(8))).await
}

#[cfg(not(target_arch = "wasm32"))]
async fn download_client() -> Result<reqwest::Client, String> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    cached_client(&CLIENT, || client(CONNECT_WAIT, READ_WAIT)).await
}

#[cfg(not(target_arch = "wasm32"))]
async fn direct_fast_client() -> Result<reqwest::Client, String> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    cached_client(&CLIENT, || direct_client(Duration::from_secs(3), Duration::from_secs(5))).await
}

/// The browser's client: its `fetch`, cached once.
#[cfg(target_arch = "wasm32")]
fn shared_client() -> Result<reqwest::Client, String> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    if let Some(c) = CLIENT.get() {
        return Ok(c.clone());
    }
    let built = reqwest::Client::builder().build().map_err(|e| format!("an HTTP client: {e}"))?;
    Ok(CLIENT.get_or_init(|| built).clone())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    /// A server that takes the connection and never answers is given up on once the read wait has passed with
    /// nothing heard (here 200 ms).
    #[test]
    fn a_server_that_never_answers_is_given_up_on() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/catalog.json", listener.local_addr().unwrap());
        // (Taken, held open and silent.)
        std::thread::spawn(move || {
            let held: Vec<_> = listener.incoming().take(1).collect();
            std::thread::sleep(Duration::from_secs(5));
            drop(held);
        });
        let client = client(CONNECT_WAIT, Duration::from_millis(200)).unwrap();
        let started = std::time::Instant::now();
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        let failed = runtime.block_on(get_with(&client, &url, 1 << 20, |_| {}));
        assert!(failed.is_err(), "{failed:?}");
        assert!(started.elapsed() < Duration::from_secs(4), "it waited {:?}", started.elapsed());
    }

    /// `run_off_ui` executes HTTP work on a Tokio worker thread rather than the caller's thread.
    #[test]
    fn http_work_runs_off_the_caller_thread() {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
        let caller = std::thread::current().id();
        let worker = runtime
            .block_on(async { tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(run_off_ui(async { Ok(std::thread::current().id()) }))) })
            .unwrap();
        assert_ne!(worker, caller);
    }
}
