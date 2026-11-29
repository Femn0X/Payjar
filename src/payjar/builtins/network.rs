//! network built-ins.
use crate::payjar::Value;
use std::{io::{BufRead, BufReader, Read, Write}, net::TcpStream, process::Command, time::Duration};

pub fn eval_net_builtin(name: &str, args: Vec<Value>) -> Value {
    match name {
        // ── HTTP (blocking, stdlib only — no extra dep) ─────────────────────
        // net.get(url) -> Str (response body) or Null on error
        "get" => {
            if args.is_empty() { crate::payjar::sdk::fail(format!("net.get() takes 1 arg")); }
            let url = args[0].to_string_repr();
            match get_req(&url) {
                Ok(body) => Value::Str(body),
                Err(e)   => { pj_eprintln!("net.get error: {}", e); Value::Null }
            }
        }
        // net.getStatus(url) -> Int (HTTP status code) or -1 on error
        "getStatus" => {
            if args.is_empty() { crate::payjar::sdk::fail(format!("net.getStatus() takes 1 arg")); }
            let url = args[0].to_string_repr();
            match get_status(&url) {
                Ok(code) => Value::Int(code),
                Err(_)   => Value::Int(-1),
            }
        }
        // net.post(url, body, content_type?) -> Str
        "post" => {
            if args.len() < 2 { crate::payjar::sdk::fail(format!("net.post() takes 2-4 args")); }
            let url  = args[0].to_string_repr();
            let body = args[1].to_string_repr();
            let ct   = if args.len() >= 3 { args[2].to_string_repr() }
                       else { "application/x-www-form-urlencoded".to_string() };
            match post_req(&url, &body, &ct) {
                Ok(resp) => Value::Str(resp),
                Err(e)   => { pj_eprintln!("net.post error: {}", e); Value::Null }
            }
        }
        // ── Raw TCP ─────────────────────────────────────────────────────────
        // net.tcpSend(host, port, data) -> Str (response, up to 64 KB)
        "tcpSend" => {
            if args.len() < 3 { crate::payjar::sdk::fail(format!("net.tcpSend() takes 3 args")); }
            let host = args[0].to_string_repr();
            let port = u16::try_from(args[1].as_int()).ok().filter(|&p| p > 0)
                .unwrap_or_else(|| crate::payjar::sdk::fail("net.tcpSend: invalid port".into()));
            let data = args[2].to_string_repr();
            match TcpStream::connect((host.as_str(), port)) {
                Err(e) => { pj_eprintln!("net.tcpSend connect error: {}", e); Value::Null }
                Ok(mut stream) => {
                    let result = (|| -> std::io::Result<Vec<u8>> {
                        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
                        stream.set_write_timeout(Some(Duration::from_secs(10)))?;
                        stream.write_all(data.as_bytes())?;
                        let mut buf = Vec::new();
                        stream.take(65_536).read_to_end(&mut buf)?;
                        Ok(buf)
                    })();
                    match result {
                        Ok(buf) => Value::Str(String::from_utf8_lossy(&buf).into_owned()),
                        Err(error) => { pj_eprintln!("net.tcpSend: {error}"); Value::Null }
                    }
                }
            }
        }
        // net.urlEncode(s) -> Str
        "urlEncode" => {
            if args.is_empty() { crate::payjar::sdk::fail(format!("net.urlEncode() takes 1 arg")); }
            let s = args[0].to_string_repr();
            let encoded: String = s.bytes().flat_map(|b| {
                if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' || b == b'~' {
                    vec![b as char]
                } else {
                    format!("%{:02X}", b).chars().collect()
                }
            }).collect();
            Value::Str(encoded)
        }
        // net.urlDecode(s) -> Str
        "urlDecode" => {
            if args.is_empty() { crate::payjar::sdk::fail(format!("net.urlDecode() takes 1 arg")); }
            let s = args[0].to_string_repr();
            let mut out = Vec::new();
            let bytes = s.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i] == b'%' && i + 2 < bytes.len() {
                    if let Some(h) = std::str::from_utf8(&bytes[i+1..i+3]).ok().and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
                        out.push(h); i += 3; continue;
                    }
                } else if bytes[i] == b'+' {
                    out.push(b' '); i += 1; continue;
                }
                out.push(bytes[i]); i += 1;
            }
            Value::Str(String::from_utf8_lossy(&out).into_owned())
        }
        // net.parseUrl(url) -> List of [scheme, host, port, path, query]
        "parseUrl" => {
            if args.is_empty() { crate::payjar::sdk::fail(format!("net.parseUrl() takes 1 arg")); }
            let url = args[0].to_string_repr();
            let parts = parse_url_parts(&url).unwrap_or_else(|error| crate::payjar::sdk::fail(format!("net.parseUrl: {error}")));
            Value::List(std::rc::Rc::new(std::cell::RefCell::new(
                parts.into_iter().map(Value::Str).collect()
            )))
        }
        _ => { crate::payjar::sdk::fail(format!("net.{}() not found", name)); }
    }
}

fn parse_url_parts(input: &str) -> Result<Vec<String>, String> {
    // Preserve support for a bare host in the parsing helper; requests
    // require explicit HTTP(S) below. The URL parser handles IPv6 and queries.
    let has_scheme = input.contains("://");
    let source = if has_scheme { input.to_owned() } else { format!("http://{input}") };
    let parsed = url::Url::parse(&source).map_err(|error| error.to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") || !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("only HTTP(S) URLs without credentials are supported".into());
    }
    let host = parsed.host_str().ok_or("missing host")?;
    let port = parsed.port_or_known_default().ok_or("missing port")?;
    if port == 0 { return Err("invalid port".into()); }
    Ok(vec![
        if has_scheme { parsed.scheme().to_owned() } else { String::new() },
        host.to_owned(), port.to_string(), parsed.path().to_owned(),
        parsed.query().unwrap_or("").to_owned(),
    ])
}

fn get_req(url: &str) -> Result<String, String> {
    let (body, _) = raw_http(url, "GET", None, None)?;
    Ok(body)
}

fn get_status(url: &str) -> Result<i64, String> {
    let (_, status) = raw_http(url, "GET", None, None)?;
    Ok(status)
}

fn post_req(url: &str, body: &str, content_type: &str) -> Result<String, String> {
    let (resp, _) = raw_http(url, "POST", Some(body), Some(content_type))?;
    Ok(resp)
}

fn https_fallback(url: &str, method: &str, body: Option<&str>, ct: Option<&str>) -> Result<(String, i64), String> {
    validate_url(url)?;
    validate_content_type(ct)?;
    if cfg!(target_os = "windows") {
        // Values are passed via environment variables, never interpolated
        // into the script, so quotes in url/body cannot inject commands.
        let mut cmd = Command::new("powershell");
        cmd.arg("-NoProfile").arg("-Command");
        cmd.env("PJ_URL", url)
           .env("PJ_BODY", body.unwrap_or(""))
           .env("PJ_CT", ct.unwrap_or("application/x-www-form-urlencoded"));
        let script = if method == "POST" {
            "$r = Invoke-WebRequest -Uri $env:PJ_URL -Method Post -Body $env:PJ_BODY -ContentType $env:PJ_CT -UseBasicParsing -TimeoutSec 15 -MaximumRedirection 0 -ErrorAction Stop; Write-Output \"$($r.StatusCode)`n$($r.Content)\""
        } else {
            "$r = Invoke-WebRequest -Uri $env:PJ_URL -Method Get -UseBasicParsing -TimeoutSec 15 -MaximumRedirection 0 -ErrorAction Stop; Write-Output \"$($r.StatusCode)`n$($r.Content)\""
        };
        let out = cmd.arg(script).output().map_err(|e| e.to_string())?;
        if !out.status.success() { return Err(format!("HTTPS request failed: {}", out.status)); }
        let resp = String::from_utf8_lossy(&out.stdout);
        let mut lines = resp.lines();
        let code = lines.next().ok_or("missing HTTP status")?.trim().parse::<i64>().map_err(|_| "invalid HTTP status")?;
        let body_out: Vec<&str> = lines.collect();
        Ok((body_out.join("\n"), code))
    } else {
        let mut cmd = Command::new("curl");
        // restrict protocols (no file://, ftp://, ...) and add a timeout
        cmd.args(["-q", "--globoff", "-sS", "--proto", "=http,https", "--max-time", "15", "--max-filesize", "16777216", "--write-out", "\n%{http_code}", "-X", method]);
        if method == "POST" {
            if let Some(c) = ct { cmd.arg("-H").arg(format!("Content-Type: {}", c)); }
            if let Some(b) = body { cmd.arg("--data-raw").arg(b); }
        }
        // `--` ends option parsing so a URL can never be read as a flag
        cmd.arg("--").arg(url);
        let out = cmd.output().map_err(|e| e.to_string())?;
        if !out.status.success() { return Err(format!("HTTPS request failed: {}", out.status)); }
        let resp = String::from_utf8_lossy(&out.stdout);
        let (body, status) = resp.rsplit_once('\n').ok_or("missing HTTP status")?;
        let status_code = status.parse::<i64>().map_err(|_| "invalid HTTP status")?;
        if !(100..=599).contains(&status_code) { return Err("invalid HTTP status".into()); }
        Ok((body.to_owned(), status_code))
    }
}

fn validate_url(url: &str) -> Result<(), String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("only http:// and https:// URLs are allowed".into());
    }
    if url.chars().any(|c| c.is_control() || c == ' ' || c == '\'' || c == '"' || c == '`') {
        return Err("invalid characters in URL".into());
    }
    parse_url_parts(url)?;
    Ok(())
}

fn validate_content_type(content_type: Option<&str>) -> Result<(), String> {
    if content_type.is_some_and(|value| value.chars().any(char::is_control)) {
        return Err("invalid content type".into());
    }
    Ok(())
}

fn raw_http(url: &str, method: &str, body: Option<&str>, ct: Option<&str>) -> Result<(String, i64), String> {
    validate_url(url)?;
    validate_content_type(ct)?;
    let parts = parse_url_parts(url)?;
    let (scheme, host, port_str, path, query) = (&parts[0], &parts[1], &parts[2], &parts[3], &parts[4]);

    // Use platform HTTPS executor if scheme is HTTPS
    if scheme == "https" {
        return https_fallback(url, method, body, ct);
    }

    let port: u16 = port_str.parse().map_err(|_| "invalid port")?;
    let full_path = if query.is_empty() { path.clone() } else { format!("{}?{}", path, query) };
    let addr = format!("{}:{}", host, port);

    let mut stream = TcpStream::connect(&addr)
        .map_err(|e| format!("connect {addr}: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(15))).map_err(|e| e.to_string())?;
    stream.set_write_timeout(Some(Duration::from_secs(10))).map_err(|e| e.to_string())?;

    let body_str = body.unwrap_or("");
    let ct_str   = ct.unwrap_or("application/x-www-form-urlencoded");
    let request  = if method == "POST" {
        format!("{} {} HTTP/1.1\r\nHost: {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            method, full_path, host, ct_str, body_str.len(), body_str)
    } else {
        format!("{} {} HTTP/1.1\r\nHost: {}\r\nConnection: close\r\n\r\n",
            method, full_path, host)
    };

    stream.write_all(request.as_bytes()).map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);

    let status_code = read_response_head(&mut reader)?;

    // Read body
    let mut resp_body = String::new();
    const MAX_BODY: u64 = 16 * 1024 * 1024;
    reader.take(MAX_BODY + 1).read_to_string(&mut resp_body).map_err(|e| e.to_string())?;
    if resp_body.len() as u64 > MAX_BODY { return Err("HTTP response body exceeds limit".into()); }

    Ok((resp_body, status_code))
}

// A remote peer must not be able to allocate arbitrarily long header lines.
fn read_response_head(reader: &mut impl BufRead) -> Result<i64, String> {
    const MAX_HEADERS: u64 = 64 * 1024;
    let mut limited = reader.take(MAX_HEADERS);
    let mut line = Vec::new();
    if limited.read_until(b'\n', &mut line).map_err(|e| e.to_string())? == 0
        || !line.ends_with(b"\r\n") {
        return Err("invalid or oversized HTTP status line".into());
    }
    let status = std::str::from_utf8(&line).map_err(|_| "invalid HTTP status line")?;
    let mut parts = status.split_whitespace();
    if !matches!(parts.next(), Some("HTTP/1.0" | "HTTP/1.1")) {
        return Err("invalid HTTP protocol".into());
    }
    let code = parts.next().and_then(|s| s.parse::<i64>().ok())
        .filter(|code| (100..=599).contains(code)).ok_or("invalid HTTP status")?;
    loop {
        line.clear();
        let size = limited.read_until(b'\n', &mut line).map_err(|e| e.to_string())?;
        if size == 0 || !line.ends_with(b"\r\n") {
            return Err("truncated or oversized HTTP headers".into());
        }
        if line == b"\r\n" { return Ok(code); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn response_headers_are_bounded_and_do_not_consume_body() {
        let mut input = std::io::Cursor::new(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\nhello");
        assert_eq!(read_response_head(&mut input).unwrap(), 200);
        let mut body = String::new();
        input.read_to_string(&mut body).unwrap();
        assert_eq!(body, "hello");
        let oversized = format!("HTTP/1.1 200 OK\r\nX-Test: {}\r\n\r\n", "a".repeat(65_536));
        assert!(read_response_head(&mut std::io::Cursor::new(oversized)).is_err());
        assert!(read_response_head(&mut std::io::Cursor::new(b"HTTP/1.1 200 OK\r\n")).is_err());
    }
    #[test]
    fn url_components_include_query_without_explicit_path() {
        assert_eq!(parse_url_parts("https://example.com?q=1").unwrap(), ["https","example.com","443","/","q=1"]);
        assert_eq!(parse_url_parts("http://[::1]:8080/path?q=1").unwrap(), ["http","[::1]","8080","/path","q=1"]);
        assert!(parse_url_parts("http://example.com:99999").is_err());
        assert!(parse_url_parts("http://user:pass@example.com").is_err());
        assert!(validate_content_type(Some("text/plain\n")).is_err());
    }
}
