//! Response bodies on their way to the client: passed through, given the page's
//! scripts and styles, or pruned as JSON.

use super::{Body, body, header, local::STYLESHEET, random_hex};
use anyhow::Result;
use async_compression::tokio::bufread::{BrotliDecoder, GzipDecoder, ZlibDecoder, ZstdDecoder};
use futures_util::{Stream, StreamExt, TryStreamExt, stream, stream::BoxStream};
use http_body_util::{BodyExt, StreamBody};
use hyper::{
    HeaderMap, Method, StatusCode,
    body::{Bytes, Frame},
    header::{ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_LENGTH, ETAG, HeaderValue},
};
use resa_core::{
    jsonprune,
    page::{Additions, csp, html},
};
use std::io;
use tokio_util::io::{ReaderStream, StreamReader};

const HEAD_LIMIT: usize = 2 << 20;
const JSON_LIMIT: usize = 32 << 20;

/// Limits the server to encodings that `decoded` can undo.
pub fn request_editable(h: &mut HeaderMap) {
    h.insert(ACCEPT_ENCODING, HeaderValue::from_static("gzip, br, zstd"));
}

fn encoding(h: &HeaderMap) -> String {
    header(h, "content-encoding").trim().to_ascii_lowercase()
}

/// Whether this response carries a body of the given media type that can be rewritten.
pub fn editable(media: &str, method: &Method, status: StatusCode, h: &HeaderMap) -> bool {
    let declared = header(h, "content-type").split(';').next().unwrap_or("");
    let readable = matches!(
        encoding(h).as_str(),
        "" | "identity" | "gzip" | "x-gzip" | "deflate" | "br" | "zstd"
    );
    declared.trim().eq_ignore_ascii_case(media)
        && readable
        && method != Method::HEAD
        && !matches!(status.as_u16(), 204 | 206 | 304)
}

fn raw(response: reqwest::Response) -> impl Stream<Item = io::Result<Bytes>> + Send + 'static {
    response.bytes_stream().map_err(io::Error::other)
}

/// The uncompressed body. Drops the headers that described the compressed one.
fn decoded(
    response: reqwest::Response,
    headers: &mut HeaderMap,
) -> BoxStream<'static, io::Result<Bytes>> {
    let encoding = encoding(headers);
    if headers.remove(CONTENT_ENCODING).is_some() {
        headers.remove(CONTENT_LENGTH);
    }
    let reader = StreamReader::new(Box::pin(raw(response)));
    match encoding.as_str() {
        "gzip" | "x-gzip" => {
            let mut decoder = GzipDecoder::new(reader);
            decoder.multiple_members(true);
            ReaderStream::new(decoder).boxed()
        }
        "deflate" => ReaderStream::new(ZlibDecoder::new(reader)).boxed(),
        "br" => ReaderStream::new(BrotliDecoder::new(reader)).boxed(),
        "zstd" => ReaderStream::new(ZstdDecoder::new(reader)).boxed(),
        _ => ReaderStream::new(reader).boxed(),
    }
}

pub fn untouched(response: reqwest::Response) -> Body {
    after(Vec::new(), raw(response))
}

fn after(prefix: Vec<u8>, rest: impl Stream<Item = io::Result<Bytes>> + Send + 'static) -> Body {
    let prefix = stream::iter((!prefix.is_empty()).then(|| Ok(Bytes::from(prefix))));
    let frames = prefix.chain(rest).map_ok(Frame::data);
    BodyExt::map_err(StreamBody::new(frames), Into::into).boxed_unsync()
}

/// Only the HTML ahead of the insertion point is buffered. The rest streams.
pub async fn inject(
    response: reqwest::Response,
    headers: &mut HeaderMap,
    additions: &Additions,
) -> Result<Body> {
    let mut chunks = decoded(response, headers);
    let mut head = Vec::new();
    let at = loop {
        if let Some(at) = html::insertion_point(&head) {
            break at;
        }
        if head.len() >= HEAD_LIMIT {
            return Ok(after(head, chunks));
        }
        match chunks.try_next().await? {
            Some(chunk) => head.extend_from_slice(&chunk),
            None if head.is_empty() => return Ok(body("")),
            None => break head.len(),
        }
    };
    let nonce = random_hex()?;
    for name in [
        "content-security-policy",
        "content-security-policy-report-only",
    ] {
        allow_nonce(headers, name, &nonce);
    }
    headers.remove(CONTENT_LENGTH);
    headers.remove(ETAG);
    let tags = additions.tags(STYLESHEET, &nonce);
    Ok(after(html::inject(&head, at, &tags, &nonce), chunks))
}

fn allow_nonce(headers: &mut HeaderMap, name: &'static str, nonce: &str) {
    let patched: Vec<HeaderValue> = headers
        .get_all(name)
        .iter()
        .map(|value| {
            let policy = value.to_str().ok();
            policy
                .and_then(|p| HeaderValue::from_str(&csp::allow(p, nonce)).ok())
                .unwrap_or_else(|| value.clone())
        })
        .collect();
    headers.remove(name);
    for value in patched {
        headers.append(name, value);
    }
}

/// The body with every expression applied, and whether any of them removed something.
pub async fn prune(
    response: reqwest::Response,
    headers: &mut HeaderMap,
    expressions: &[&str],
) -> Result<(Body, bool)> {
    let mut chunks = decoded(response, headers);
    let mut data = Vec::new();
    while let Some(chunk) = chunks.try_next().await? {
        data.extend_from_slice(&chunk);
        if data.len() > JSON_LIMIT {
            headers.remove(CONTENT_LENGTH);
            return Ok((after(data, chunks), false));
        }
    }
    let mut changed = false;
    for expression in expressions {
        if let Some(pruned) = jsonprune::prune(expression, &data) {
            data = pruned;
            changed = true;
        }
    }
    headers.insert(CONTENT_LENGTH, data.len().into());
    if changed {
        headers.remove(ETAG);
    }
    Ok((body(data), changed))
}
