//! Reiner Loopback-HTTP-Server (`127.0.0.1:0`) für Videostreaming (E-88).
//!
//! Android WebViews `shouldInterceptRequest` (Tauris `slowshow://`) hat bei
//! großen MP4/MOV/WebM-Dateien (> 2 MB) Probleme mit `206 Partial Content`
//! (`ffmpeg_demuxer: PIPELINE_ERROR_READ`). Über echtes HTTP/1.1 auf Loopback
//! laufen `Range`-Requests und Seeking (`moov`-Atom am Dateiende) nativ und
//! speicherschonend (64-KB-Chunks, ohne das Video in den RAM zu laden).

use crate::cache::parse_byte_range;
use crate::state::AppState;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use std::io::SeekFrom;
use tauri::{AppHandle, Manager};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

/// Hält den zugewiesenen lokalen Port des Loopback-Medienservers.
pub struct MediaServer {
    port: u16,
}

impl MediaServer {
    /// Bindet synchron einen freien Loopback-Port (`127.0.0.1:0`) und startet
    /// den Streaming-Server im Hintergrund. So steht der Port fest, noch bevor
    /// die WebView geladen wird.
    pub fn start(app: AppHandle) -> Self {
        let std_listener = match std::net::TcpListener::bind("127.0.0.1:0") {
            Ok(l) => l,
            Err(e) => {
                log::warn!("Lokaler Medienserver konnte nicht binden: {e}");
                return Self { port: 0 };
            }
        };
        let port = std_listener.local_addr().map(|a| a.port()).unwrap_or(0);
        if let Err(e) = std_listener.set_nonblocking(true) {
            log::warn!("Lokaler Medienserver nonblocking fehlgeschlagen: {e}");
            return Self { port: 0 };
        }

        tauri::async_runtime::spawn(async move {
            let listener = match tokio::net::TcpListener::from_std(std_listener) {
                Ok(l) => l,
                Err(e) => {
                    log::warn!("Lokaler Medienserver tokio-Umwandlung fehlgeschlagen: {e}");
                    return;
                }
            };
            let router = Router::new()
                .route("/media/{id}", get(serve_media))
                .with_state(app);
            if let Err(e) = axum::serve(listener, router).await {
                log::warn!("Lokaler Medienserver beendet: {e}");
            }
        });

        log::info!("Lokaler Medienserver lauscht auf 127.0.0.1:{port}");
        Self { port }
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

async fn serve_media(
    State(app): State<AppHandle>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Response {
    let resolved = {
        let state = app.state::<AppState>();
        let Ok(cache) = state.cache.lock() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        cache.index().get(&id).map(|e| {
            let path = cache.media_path(&e.id, e.media_kind);
            let content_type = if e.is_video() {
                e.mime_type
                    .clone()
                    .unwrap_or_else(|| "video/mp4".to_string())
            } else {
                "image/jpeg".to_string()
            };
            (path, content_type)
        })
    };

    let Some((path, content_type)) = resolved else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let mut file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    let total_len = match file.metadata().await {
        Ok(m) => m.len(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };

    let range_header = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok());

    let (status, start, len, content_range) = if let Some(raw) = range_header {
        let Some((s, e)) = parse_byte_range(raw, total_len) else {
            return Response::builder()
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{total_len}"))
                .body(Body::empty())
                .unwrap_or_else(|_| StatusCode::RANGE_NOT_SATISFIABLE.into_response());
        };
        let len = e - s + 1;
        (
            StatusCode::PARTIAL_CONTENT,
            s,
            len,
            Some(format!("bytes {s}-{e}/{total_len}")),
        )
    } else {
        (StatusCode::OK, 0, total_len, None)
    };

    if start > 0 && file.seek(SeekFrom::Start(start)).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }

    let stream = futures_util::stream::unfold((file, len), |(mut f, mut rem)| async move {
        if rem == 0 {
            return None;
        }
        let chunk_size = rem.min(64 * 1024) as usize;
        let mut buf = vec![0u8; chunk_size];
        match f.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                rem -= n as u64;
                Some((Ok::<_, std::io::Error>(buf), (f, rem)))
            }
            Err(e) => Some((Err(e), (f, 0))),
        }
    });

    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, len.to_string())
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::CACHE_CONTROL, "no-store");
    if let Some(cr) = content_range {
        builder = builder.header(header::CONTENT_RANGE, cr);
    }
    builder
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
