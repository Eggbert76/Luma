//! Transport rules shared by every request: error wording and what may be retried.
pub const DROPPED: &str = "The server closed the connection before replying. Try again.";

/// Explain a WinHTTP failure code in words a person can act on.
pub fn transport_error(code: i32) -> String {
    match code {
        12002 => "Connection timed out. Check the server address, port and network.".into(),
        12175 => "Secure connection failed. Check the HTTPS hostname and certificate, or use explicit HTTP on a trusted local network.".into(),
        12007 => "Server name was not found. Check the hostname and DNS.".into(),
        12029 => "Cannot reach the server. Check the address, port and whether Jellyfin is running.".into(),
        // Connection reset or closed, and a reply that ended before its headers.
        12030 | 12152 => DROPPED.into(),
        _ => format!("Connection failed (Windows error {code}). Check the server address and network."),
    }
}

/// Only a read whose connection dropped is repeated. A write may already have
/// taken effect, and repeating a timeout would only double the wait.
pub fn may_retry(verb: &str, error: &str) -> bool {
    verb == "GET" && error == DROPPED
}

#[test]
fn only_dropped_reads_are_retried() {
    for code in [12030, 12152] {
        assert!(may_retry("GET", &transport_error(code)));
        assert!(!may_retry("POST", &transport_error(code)));
        assert!(!may_retry("DELETE", &transport_error(code)));
    }
    for code in [12002, 12007, 12029, 12175, 5] {
        assert!(!may_retry("GET", &transport_error(code)));
    }
    assert!(transport_error(12002).contains("timed out"));
}
