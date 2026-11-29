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
            let port = args[1].as_int() as u16;
            let data = args[2].to_string_repr();
            let addr = format!("{}:{}", host, port);
            match TcpStream::connect(&addr) {
                Err(e) => { pj_eprintln!("net.tcpSend connect error: {}", e); Value::Null }
                Ok(mut stream) => {
                    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
                    stream.write_all(data.as_bytes()).ok();
                    let mut buf = Vec::new();
                    stream.read_to_end(&mut buf).ok();
                    Value::Str(String::from_utf8_lossy(&buf).into_owned())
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
            let parts = parse_url_parts(&url);
            Value::List(std::rc::Rc::new(std::cell::RefCell::new(
                parts.into_iter().map(Value::Str).collect()
            )))
        }
        _ => { crate::payjar::sdk::fail(format!("net.{}() not found", name)); }
    }
}

fn parse_url_parts(url: &str) -> Vec<String> {
    let (scheme, rest) = if let Some(s) = url.strip_prefix("https://") { ("https".to_string(), s) }
                          else if let Some(s) = url.strip_prefix("http://") { ("http".to_string(), s) }
                          else { ("".to_string(), url) };
    let (hostport, path_query) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None    => (rest, "/"),
    };
    let (host, port) = match hostport.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.to_string()),
        None => (hostport.to_string(), if scheme == "https" { "443".to_string() } else { "80".to_string() }),
    };
    let (path, query) = match path_query.find('?') {
        Some(i) => (&path_query[..i], &path_query[i+1..]),
        None    => (path_query, ""),
    };
    vec![scheme, host, port, path.to_string(), query.to_string()]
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
    if cfg!(target_os = "windows") {
        // Values are passed via environment variables, never interpolated
        // into the script, so quotes in url/body cannot inject commands.
        let mut cmd = Command::new("powershell");
        cmd.arg("-NoProfile").arg("-Command");
        cmd.env("PJ_URL", url)
           .env("PJ_BODY", body.unwrap_or(""))
           .env("PJ_CT", ct.unwrap_or("application/x-www-form-urlencoded"));
        let script = if method == "POST" {
            "$r = Invoke-WebRequest -Uri $env:PJ_URL -Method Post -Body $env:PJ_BODY -ContentType $env:PJ_CT -UseBasicParsing; Write-Output \"$($r.StatusCode)`n$($r.Content)\""
        } else {
            "$r = Invoke-WebRequest -Uri $env:PJ_URL -Method Get -UseBasicParsing; Write-Output \"$($r.StatusCode)`n$($r.Content)\""
        };
        let out = cmd.arg(script).output().map_err(|e| e.to_string())?;
        let resp = String::from_utf8_lossy(&out.stdout);
        let mut lines = resp.lines();
        let code = lines.next().and_then(|s| s.trim().parse::<i64>().ok()).unwrap_or(200);
        let body_out: Vec<&str> = lines.collect();
        Ok((body_out.join("\n"), code))
    } else {
        let mut cmd = Command::new("curl");
        // restrict protocols (no file://, ftp://, ...) and add a timeout
        cmd.args(["-s", "-i", "--proto", "=http,https", "--max-time", "15", "-X", method]);
        if method == "POST" {
            if let Some(c) = ct { cmd.arg("-H").arg(format!("Content-Type: {}", c)); }
            if let Some(b) = body { cmd.arg("-d").arg(b); }
        }
        // `--` ends option parsing so a URL can never be read as a flag
        cmd.arg("--").arg(url);
        let out = cmd.output().map_err(|e| e.to_string())?;
        let resp = String::from_utf8_lossy(&out.stdout).to_string();

        let mut parts = resp.splitn(2, "\r\n\r\n");
        let headers = parts.next().unwrap_or("");
        let body_out = parts.next().unwrap_or("").to_string();

        let status_code = headers
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse().ok())
            .unwrap_or(200);

        Ok((body_out, status_code))
    }
}

fn validate_url(url: &str) -> Result<(), String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("only http:// and https:// URLs are allowed".into());
    }
    if url.chars().any(|c| c.is_control() || c == ' ' || c == '\'' || c == '"' || c == '`') {
        return Err("invalid characters in URL".into());
    }
    Ok(())
}

fn raw_http(url: &str, method: &str, body: Option<&str>, ct: Option<&str>) -> Result<(String, i64), String> {
    validate_url(url)?;
    let parts = parse_url_parts(url);
    let (scheme, host, port_str, path, query) = (&parts[0], &parts[1], &parts[2], &parts[3], &parts[4]);

    // Use platform HTTPS executor if scheme is HTTPS
    if scheme == "https" {
        return https_fallback(url, method, body, ct);
    }

    let port: u16 = port_str.parse().unwrap_or(80);
    let full_path = if query.is_empty() { path.clone() } else { format!("{}?{}", path, query) };
    let addr = format!("{}:{}", host, port);

    let mut stream = TcpStream::connect(&addr)
        .map_err(|e| format!("connect {addr}: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(15))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(10))).ok();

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

    // Parse status line
    let mut status_line = String::new();
    reader.read_line(&mut status_line).map_err(|e| e.to_string())?;
    let status_code: i64 = status_line.split_whitespace().nth(1)
        .and_then(|s| s.parse().ok()).unwrap_or(0);

    // Skip headers
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).map_err(|e| e.to_string())?;
        if line == "\r\n" || line.is_empty() { break; }
    }

    // Read body
    let mut resp_body = String::new();
    reader.read_to_string(&mut resp_body).map_err(|e| e.to_string())?;

    Ok((resp_body, status_code))
}
