use std::fs::File;
use std::io::Read;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener as StdTcpListener};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use hickory_resolver::config::{NameServerConfig, ResolverConfig};
use hickory_resolver::net::runtime::TokioRuntimeProvider;
use hickory_resolver::{Resolver, TokioResolver};
use tokio::io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::time::timeout;
use url::Url;

const QUAD9_IPV4: Ipv4Addr = Ipv4Addr::new(9, 9, 9, 9);
const QUAD9_HOST: &str = "dns.quad9.net";
const MAX_HEADER_BYTES: usize = 64 * 1024;

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let mut output = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let first = u32::from(chunk[0]);
        let second = chunk.get(1).copied().map(u32::from);
        let third = chunk.get(2).copied().map(u32::from);
        let bits = (first << 16) | (second.unwrap_or(0) << 8) | third.unwrap_or(0);

        output.push(TABLE[((bits >> 18) & 0x3f) as usize] as char);
        output.push(TABLE[((bits >> 12) & 0x3f) as usize] as char);
        output.push(second.map_or('=', |_| TABLE[((bits >> 6) & 0x3f) as usize] as char));
        output.push(third.map_or('=', |_| TABLE[(bits & 0x3f) as usize] as char));
    }
    output
}

#[cfg(test)]
mod tests {
    use super::encode_base64;

    #[test]
    fn proxy_credentials_use_standard_base64() {
        assert_eq!(encode_base64(b"aurum:abc"), "YXVydW06YWJj");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
    }
}

pub struct DnsProxy {
    address: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
    token: String,
}

impl DnsProxy {
    pub fn start() -> Result<Self, String> {
        let listener = StdTcpListener::bind(("127.0.0.1", 0))
            .map_err(|error| format!("could not bind the browser DNS proxy: {error}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| format!("could not prepare the browser DNS proxy: {error}"))?;
        let address = listener
            .local_addr()
            .map_err(|error| format!("could not read the browser DNS proxy address: {error}"))?;
        let mut token_bytes = [0_u8; 32];
        File::open("/dev/urandom")
            .and_then(|mut random| random.read_exact(&mut token_bytes))
            .map_err(|error| format!("could not create a private proxy credential: {error}"))?;
        let token = token_bytes
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let expected_auth: Arc<str> = Arc::from(format!(
            "Basic {}",
            encode_base64(format!("aurum:{token}").as_bytes())
        ));
        let (shutdown_tx, shutdown_rx) = oneshot::channel();

        thread::Builder::new()
            .name("aurum-quad9-proxy".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .thread_name("aurum-quad9")
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        eprintln!("[aurum/dns] failed to start DNS runtime: {error}");
                        return;
                    }
                };

                let result = runtime.block_on(async move {
                    let listener = TcpListener::from_std(listener).map_err(|error| {
                        format!("failed to start local proxy listener: {error}")
                    })?;
                    let resolvers = Quad9Resolvers::new()?;
                    tokio::select! {
                        _ = shutdown_rx => Ok(()),
                        result = serve(listener, resolvers, expected_auth) => result,
                    }
                });

                if let Err(error) = result {
                    eprintln!("[aurum/dns] local proxy stopped: {error}");
                }
            })
            .map_err(|error| format!("could not start the browser DNS proxy thread: {error}"))?;

        eprintln!(
            "[aurum/dns] Quad9 encrypted DNS enabled: DoQ first, DoH3 fallback; proxy at {address}"
        );

        Ok(Self {
            address,
            shutdown: Some(shutdown_tx),
            token,
        })
    }

    pub fn proxy_uri(&self) -> String {
        format!("http://aurum:{}@{}", self.token, self.address)
    }
}

impl Drop for DnsProxy {
    fn drop(&mut self) {
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
    }
}

struct Quad9Resolvers {
    doq: TokioResolver,
    doh3: TokioResolver,
}

impl Quad9Resolvers {
    fn new() -> Result<Self, String> {
        let ip = IpAddr::V4(QUAD9_IPV4);
        let server_name: Arc<str> = Arc::from(QUAD9_HOST);

        let doq_config = ResolverConfig::from_parts(
            None,
            Vec::new(),
            vec![NameServerConfig::quic(ip, server_name.clone())],
        );
        let doh3_config = ResolverConfig::from_parts(
            None,
            Vec::new(),
            vec![NameServerConfig::h3(
                ip,
                server_name,
                Some(Arc::from("/dns-query")),
            )],
        );

        let doq = Resolver::builder_with_config(doq_config, TokioRuntimeProvider::default())
            .build()
            .map_err(|error| format!("could not configure Quad9 DNS-over-QUIC: {error}"))?;
        let doh3 = Resolver::builder_with_config(doh3_config, TokioRuntimeProvider::default())
            .build()
            .map_err(|error| format!("could not configure Quad9 DNS-over-HTTP/3: {error}"))?;

        Ok(Self { doq, doh3 })
    }

    async fn resolve(&self, host: &str) -> Result<Vec<IpAddr>, String> {
        if let Ok(address) = host.parse::<IpAddr>() {
            return Ok(vec![address]);
        }
        if host.eq_ignore_ascii_case("localhost") {
            return Ok(vec![IpAddr::V4(Ipv4Addr::LOCALHOST)]);
        }

        let query_name = format!("{}.", host.trim_end_matches('.'));
        match lookup(&self.doq, &query_name).await {
            Ok(addresses) if !addresses.is_empty() => Ok(addresses),
            Ok(_) => {
                eprintln!(
                    "[aurum/dns] Quad9 DoQ returned no addresses for {host}; retrying over DoH3"
                );
                lookup(&self.doh3, &query_name).await
            }
            Err(doq_error) => {
                eprintln!(
                    "[aurum/dns] Quad9 DoQ failed for {host}: {doq_error}; retrying over DoH3"
                );
                lookup(&self.doh3, &query_name).await
            }
        }
    }
}

async fn lookup(resolver: &TokioResolver, host: &str) -> Result<Vec<IpAddr>, String> {
    let result = timeout(Duration::from_secs(8), resolver.lookup_ip(host))
        .await
        .map_err(|_| "DNS query timed out".to_owned())?
        .map_err(|error| error.to_string())?;
    Ok(result.iter().collect())
}

async fn serve(
    listener: TcpListener,
    resolvers: Quad9Resolvers,
    expected_auth: Arc<str>,
) -> Result<(), String> {
    let resolvers = Arc::new(resolvers);
    loop {
        let (client, peer) = listener
            .accept()
            .await
            .map_err(|error| format!("proxy accept failed: {error}"))?;
        let resolvers = resolvers.clone();
        let expected_auth = expected_auth.clone();
        tokio::spawn(async move {
            if let Err(error) = handle_connection(client, resolvers, expected_auth).await {
                eprintln!("[aurum/dns] proxy request from {peer} failed: {error}");
            }
        });
    }
}

async fn handle_connection(
    mut client: TcpStream,
    resolvers: Arc<Quad9Resolvers>,
    expected_auth: Arc<str>,
) -> Result<(), String> {
    let (head, remainder) = read_header(&mut client)
        .await
        .map_err(|error| format!("could not read proxy request: {error}"))?;
    let head_text = std::str::from_utf8(&head)
        .map_err(|_| "proxy request headers were not valid UTF-8".to_owned())?;
    let supplied_auth = head_text.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("proxy-authorization")
            .then(|| value.trim())
    });
    if supplied_auth != Some(expected_auth.as_ref()) {
        client
            .write_all(
                b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"Aurum DNS proxy\"\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
            )
            .await
            .map_err(|error| format!("could not reject unauthorised proxy request: {error}"))?;
        return Err("proxy request did not include the private browser credential".into());
    }
    let mut lines = head_text.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| "proxy request did not contain a request line".to_owned())?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| "proxy request did not contain a method".to_owned())?;
    let target = parts
        .next()
        .ok_or_else(|| "proxy request did not contain a target".to_owned())?;
    let version = parts.next().unwrap_or("HTTP/1.1");

    if method.eq_ignore_ascii_case("CONNECT") {
        let url = Url::parse(&format!("https://{target}/"))
            .map_err(|_| "invalid CONNECT destination".to_owned())?;
        let host = url
            .host_str()
            .ok_or_else(|| "CONNECT destination has no host".to_owned())?;
        let port = url.port_or_known_default().unwrap_or(443);
        let mut upstream = match connect_host(&resolvers, host, port).await {
            Ok(stream) => stream,
            Err(error) => {
                send_bad_gateway(&mut client).await;
                return Err(error);
            }
        };

        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await
            .map_err(|error| format!("could not establish CONNECT tunnel: {error}"))?;
        if !remainder.is_empty() {
            upstream
                .write_all(&remainder)
                .await
                .map_err(|error| format!("could not forward initial tunnel data: {error}"))?;
        }
        let _ = copy_bidirectional(&mut client, &mut upstream).await;
        return Ok(());
    }

    let url = match Url::parse(target) {
        Ok(url) if url.scheme() == "http" => url,
        _ => {
            send_bad_gateway(&mut client).await;
            return Err(
                "only absolute HTTP URLs and CONNECT requests are supported by the DNS proxy"
                    .into(),
            );
        }
    };
    let host = url
        .host_str()
        .ok_or_else(|| "HTTP proxy target has no host".to_owned())?;
    let port = url.port_or_known_default().unwrap_or(80);
    let mut upstream = match connect_host(&resolvers, host, port).await {
        Ok(stream) => stream,
        Err(error) => {
            send_bad_gateway(&mut client).await;
            return Err(error);
        }
    };

    let path = if url.path().is_empty() {
        "/"
    } else {
        url.path()
    };
    let origin_form = match url.query() {
        Some(query) => format!("{path}?{query}"),
        None => path.to_owned(),
    };
    let mut forwarded = format!("{method} {origin_form} {version}\r\n");
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let name = line.split_once(':').map(|(name, _)| name).unwrap_or("");
        if name.eq_ignore_ascii_case("connection")
            || name.eq_ignore_ascii_case("proxy-connection")
            || name.eq_ignore_ascii_case("proxy-authorization")
        {
            continue;
        }
        forwarded.push_str(line);
        forwarded.push_str("\r\n");
    }
    forwarded.push_str("Connection: close\r\n\r\n");

    upstream
        .write_all(forwarded.as_bytes())
        .await
        .map_err(|error| format!("could not forward HTTP request headers: {error}"))?;
    if !remainder.is_empty() {
        upstream
            .write_all(&remainder)
            .await
            .map_err(|error| format!("could not forward HTTP request body: {error}"))?;
    }
    let _ = copy_bidirectional(&mut client, &mut upstream).await;
    Ok(())
}

async fn read_header(stream: &mut TcpStream) -> std::io::Result<(Vec<u8>, Vec<u8>)> {
    let mut bytes = Vec::with_capacity(4096);
    let mut chunk = [0_u8; 4096];

    loop {
        let count = stream.read(&mut chunk).await?;
        if count == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "connection closed before request headers completed",
            ));
        }
        bytes.extend_from_slice(&chunk[..count]);
        if let Some(position) = bytes.windows(4).position(|window| window == b"\r\n\r\n") {
            let end = position + 4;
            let remainder = bytes.split_off(end);
            return Ok((bytes, remainder));
        }
        if bytes.len() > MAX_HEADER_BYTES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "proxy request headers exceeded 64 KiB",
            ));
        }
    }
}

async fn connect_host(
    resolvers: &Quad9Resolvers,
    host: &str,
    port: u16,
) -> Result<TcpStream, String> {
    let addresses = resolvers.resolve(host).await?;
    let mut last_error = None;
    for address in addresses {
        let socket = SocketAddr::new(address, port);
        match timeout(Duration::from_secs(8), TcpStream::connect(socket)).await {
            Ok(Ok(stream)) => return Ok(stream),
            Ok(Err(error)) => last_error = Some(error.to_string()),
            Err(_) => last_error = Some(format!("connection to {socket} timed out")),
        }
    }
    Err(format!(
        "could not connect to {host}:{port} using Quad9-resolved addresses: {}",
        last_error.unwrap_or_else(|| "no usable addresses".to_owned())
    ))
}

async fn send_bad_gateway(client: &mut TcpStream) {
    let _ = client
        .write_all(b"HTTP/1.1 502 Bad Gateway\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
        .await;
}
