//! Reading problems out of mpv's log: HTTP errors and audio that cannot
//! be decoded. Only fixed phrases are matched; URLs in the text are never
//! kept.

use std::collections::VecDeque;

/// The HTTP status of a failed request, from a log line such as
/// `[curl] error: HTTP error 502`.
pub fn http_status(prefix: &str, text: &str) -> Option<u16> {
    if prefix != "curl" && prefix != "stream" {
        return None;
    }
    let code = text.trim().strip_prefix("HTTP error ")?;
    code.split_whitespace().next()?.parse().ok()
}

/// A log line saying a packet of audio could not be decoded.
pub fn is_audio_decode_error(prefix: &str, text: &str) -> bool {
    prefix == "ad" && text.starts_with("Error decoding audio")
}

/// Audio errors in this many seconds…
pub const AUDIO_ERROR_WINDOW_SECS: f64 = 5.0;
/// …this many times mean the audio is broken, not just a glitch.
pub const AUDIO_ERROR_LIMIT: usize = 20;

/// Counts errors in a sliding time window.
#[derive(Debug, Default)]
pub struct ErrorBurst {
    times: VecDeque<f64>,
}

impl ErrorBurst {
    /// Records an error at `time` (seconds); true once there have been
    /// [`AUDIO_ERROR_LIMIT`] within [`AUDIO_ERROR_WINDOW_SECS`].
    pub fn record(&mut self, time: f64) -> bool {
        self.times.push_back(time);
        while self
            .times
            .front()
            .is_some_and(|&t| time - t > AUDIO_ERROR_WINDOW_SECS)
        {
            self.times.pop_front();
        }
        self.times.len() >= AUDIO_ERROR_LIMIT
    }

    pub fn clear(&mut self) {
        self.times.clear();
    }
}

/// A network problem named in mpv's log. Builds with libcurl and with
/// FFmpeg's own HTTP word it differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetError {
    /// HTTP 407: the proxy server refused the login.
    ProxyLogin,
    /// No connection: refused, timed out, or a proxy tunnel that failed
    /// (curl reports a refused login on an HTTPS tunnel this way).
    Connect,
    /// The server's name could not be resolved.
    Resolve,
}

pub fn net_error(prefix: &str, text: &str) -> Option<NetError> {
    if !(prefix == "curl" || prefix == "stream" || prefix.starts_with("ffmpeg")) {
        return None;
    }
    if text.contains("HTTP error 407") {
        Some(NetError::ProxyLogin)
    } else if text.contains("resolve proxy") {
        Some(NetError::Connect)
    } else if text.contains("resolve host") {
        Some(NetError::Resolve)
    } else if text.contains("Could not connect")
        || text.contains("Couldn't connect")
        || text.contains("Connection to tcp://")
        || text.contains("Connection refused")
    {
        Some(NetError::Connect)
    } else {
        None
    }
}

/// How streams reach the internet (see `proxy::ProxyUrl::mpv_value`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Direct,
    HttpProxy,
    /// A SOCKS proxy is set, but streams go direct (FFmpeg has no SOCKS).
    SocksProxy,
}

const CHECK_PROXY: &str = "Check the proxy in Settings → Network";

/// What a network problem means on this route, for the user.
fn net_text(net: NetError, route: Route) -> String {
    match (net, route) {
        (NetError::ProxyLogin, _) => {
            format!("the proxy server rejected the user name or password (HTTP 407). {CHECK_PROXY}")
        }
        (NetError::Connect, Route::HttpProxy) => format!(
            "no connection through the proxy server: it is unreachable or rejected the login. \
             {CHECK_PROXY}"
        ),
        (NetError::Resolve, Route::HttpProxy) => {
            format!("the proxy server's name could not be found. {CHECK_PROXY}")
        }
        (_, Route::SocksProxy) => "the channel's server could not be reached directly. \
             Streams do not go through a SOCKS proxy, only through an HTTP proxy \
             (Settings → Network)"
            .to_string(),
        (NetError::Resolve, Route::Direct) => "the channel's server could not be found \
             (no internet connection, or the address in the playlist is wrong)"
            .to_string(),
        (NetError::Connect, Route::Direct) => "no connection to the channel's server \
             (no internet connection, or the channel is offline)"
            .to_string(),
    }
}

/// Why playback failed, for the user. `msg` is mpv's reason ("loading
/// failed"), `http` the server's answer if one was logged, `net` a network
/// problem from the log, `route` how streams go out, `archive` that a
/// programme from the archive was asked for.
pub fn failure_text(
    msg: &str,
    http: Option<u16>,
    net: Option<NetError>,
    route: Route,
    archive: bool,
) -> String {
    let net = net.or((http == Some(407)).then_some(NetError::ProxyLogin));
    if let Some(net) = net {
        return net_text(net, route);
    }
    match (archive, http) {
        (true, Some(code)) => format!(
            "the provider's archive did not answer (HTTP {code}). \
             This programme may not be recorded"
        ),
        (true, None) => format!("the provider's archive did not answer ({msg})"),
        (false, Some(code)) => format!("{msg} (the server answered HTTP {code})"),
        (false, None) => msg.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_http_status() {
        assert_eq!(http_status("curl", "HTTP error 502"), Some(502));
        assert_eq!(http_status("stream", " HTTP error 404 "), Some(404));
        assert_eq!(
            http_status("curl", "TLS certificate verification failed."),
            None
        );
        assert_eq!(http_status("cplayer", "HTTP error 502"), None);
        assert_eq!(http_status("curl", "HTTP error x"), None);
    }

    #[test]
    fn recognises_audio_decode_errors() {
        assert!(is_audio_decode_error("ad", "Error decoding audio."));
        assert!(!is_audio_decode_error("vd", "Error decoding audio."));
        assert!(!is_audio_decode_error("ad", "Selected decoder: aac"));
    }

    #[test]
    fn a_burst_counts_only_recent_errors() {
        let mut burst = ErrorBurst::default();
        // Sporadic glitches over a long time never add up.
        for i in 0..100 {
            assert!(!burst.record(f64::from(i) * 10.0));
        }
        burst.clear();
        let hits: Vec<bool> = (0..AUDIO_ERROR_LIMIT)
            .map(|i| burst.record(i as f64 * 0.1))
            .collect();
        assert!(!hits[AUDIO_ERROR_LIMIT - 2]);
        assert!(hits[AUDIO_ERROR_LIMIT - 1]);
    }

    #[test]
    fn failure_texts() {
        let text =
            |http, archive| failure_text("loading failed", http, None, Route::Direct, archive);
        assert_eq!(text(None, false), "loading failed");
        assert_eq!(
            text(Some(404), false),
            "loading failed (the server answered HTTP 404)"
        );
        assert!(text(Some(502), true).contains("archive"));
        assert!(text(Some(502), true).contains("502"));
        assert!(text(None, true).contains("loading failed"));
    }

    #[test]
    fn reads_network_errors_in_curl_and_ffmpeg_wording() {
        let cases = [
            // libcurl (Windows build); a refused login on an HTTPS tunnel.
            (
                "curl",
                "error: Could not connect to server",
                Some(NetError::Connect),
            ),
            (
                "curl",
                "error: Could not resolve hostname",
                Some(NetError::Resolve),
            ),
            (
                "curl",
                "error: Could not resolve proxy name",
                Some(NetError::Connect),
            ),
            ("curl", "HTTP error 407", Some(NetError::ProxyLogin)),
            // FFmpeg's HTTP (Linux builds).
            (
                "ffmpeg",
                "http: HTTP error 407 Proxy Authentication Required",
                Some(NetError::ProxyLogin),
            ),
            (
                "ffmpeg",
                "httpproxy: HTTP error 407 Proxy Authentication Required",
                Some(NetError::ProxyLogin),
            ),
            (
                "ffmpeg",
                "tcp: Failed to resolve hostname tv.example: Name or service not known",
                Some(NetError::Resolve),
            ),
            (
                "ffmpeg",
                "tcp: Connection to tcp://127.0.0.1:9 failed: Connection refused",
                Some(NetError::Connect),
            ),
            // Other parts of mpv, and lines that are no errors.
            ("ytdl_hook", "Failed to resolve 'tv.example'", None),
            ("curl", "Opening https://example.com/live.m3u8", None),
            ("ffmpeg", "http: HTTP error 404 Not Found", None),
        ];
        for (prefix, text, want) in cases {
            assert_eq!(net_error(prefix, text), want, "{prefix}: {text}");
        }
    }

    #[test]
    fn network_failures_name_the_route() {
        let text = |net, route| failure_text("loading failed", None, Some(net), route, false);
        let login = text(NetError::ProxyLogin, Route::HttpProxy);
        assert!(
            login.contains("rejected") && login.contains("Settings → Network"),
            "{login}"
        );
        assert!(text(NetError::Connect, Route::HttpProxy).contains("proxy"));
        assert!(text(NetError::Resolve, Route::HttpProxy).contains("proxy"));
        assert!(text(NetError::Resolve, Route::SocksProxy).contains("SOCKS"));
        assert!(text(NetError::Connect, Route::SocksProxy).contains("SOCKS"));
        assert!(!text(NetError::Resolve, Route::Direct).contains("proxy"));
        assert!(text(NetError::Connect, Route::Direct).contains("internet"));
        // An HTTP 407 alone means the same as the log line.
        assert_eq!(
            failure_text("loading failed", Some(407), None, Route::HttpProxy, false),
            login
        );
    }
}
