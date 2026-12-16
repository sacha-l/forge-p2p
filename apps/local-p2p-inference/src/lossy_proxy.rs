//! Userspace TCP proxy that injects delay and connection/chunk drops.
//!
//! Used by the `swarm` branch tests to approximate drone-mesh conditions
//! without root or `tc netem`. Not a perfect PHY simulator: it operates on
//! TCP byte streams (delay + reset/drop), which is enough to stress discovery
//! dials and RPC-like request/response loops in CI.

use std::io;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use rand::Rng;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::time::sleep;

/// Loss / delay profile applied to each proxied connection.
#[derive(Debug, Clone)]
pub struct LossyConfig {
    /// Fixed one-way delay applied before each forwarded chunk (both directions).
    pub delay: Duration,
    /// Extra uniform jitter in `[0, delay_jitter]` added to each chunk delay.
    pub delay_jitter: Duration,
    /// Probability in `[0.0, 1.0]` of dropping a brand-new client connection
    /// before dialing upstream (simulates severe loss / unreachable peer).
    pub drop_connect_probability: f64,
    /// Probability in `[0.0, 1.0]` of aborting a live stream when a chunk is
    /// about to be forwarded (simulates mid-transfer blackout).
    pub drop_chunk_probability: f64,
}

impl Default for LossyConfig {
    fn default() -> Self {
        Self {
            delay: Duration::from_millis(0),
            delay_jitter: Duration::from_millis(0),
            drop_connect_probability: 0.0,
            drop_chunk_probability: 0.0,
        }
    }
}

/// Counters exposed to tests.
#[derive(Debug, Default)]
pub struct LossyStats {
    pub accepted: AtomicU64,
    pub dropped_on_accept: AtomicU64,
    pub upstream_ok: AtomicU64,
    pub chunks_forwarded: AtomicU64,
    pub chunks_dropped: AtomicU64,
    pub bytes_forwarded: AtomicU64,
}

impl LossyStats {
    pub fn snapshot(&self) -> LossySnapshot {
        LossySnapshot {
            accepted: self.accepted.load(Ordering::Relaxed),
            dropped_on_accept: self.dropped_on_accept.load(Ordering::Relaxed),
            upstream_ok: self.upstream_ok.load(Ordering::Relaxed),
            chunks_forwarded: self.chunks_forwarded.load(Ordering::Relaxed),
            chunks_dropped: self.chunks_dropped.load(Ordering::Relaxed),
            bytes_forwarded: self.bytes_forwarded.load(Ordering::Relaxed),
        }
    }
}

/// Owned copy of [`LossyStats`] for assertions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LossySnapshot {
    pub accepted: u64,
    pub dropped_on_accept: u64,
    pub upstream_ok: u64,
    pub chunks_forwarded: u64,
    pub chunks_dropped: u64,
    pub bytes_forwarded: u64,
}

/// Handle that stops the proxy when dropped or when [`ProxyHandle::stop`] is called.
pub struct ProxyHandle {
    shutdown: Option<oneshot::Sender<()>>,
    pub listen_addr: SocketAddr,
    pub stats: Arc<LossyStats>,
}

impl ProxyHandle {
    /// Signal the accept loop to exit.
    pub fn stop(mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for ProxyHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

/// Bind `listen`, forward to `upstream` under `config`. Returns once listening.
pub async fn start_lossy_proxy(
    listen: SocketAddr,
    upstream: SocketAddr,
    config: LossyConfig,
) -> io::Result<ProxyHandle> {
    let listener = TcpListener::bind(listen).await?;
    let listen_addr = listener.local_addr()?;
    let stats = Arc::new(LossyStats::default());
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    let stats_task = stats.clone();
    let config = Arc::new(config);

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => break,
                accepted = listener.accept() => {
                    let Ok((client, _)) = accepted else { continue };
                    stats_task.accepted.fetch_add(1, Ordering::Relaxed);
                    let cfg = config.clone();
                    let st = stats_task.clone();
                    tokio::spawn(async move {
                        handle_client(client, upstream, cfg, st).await;
                    });
                }
            }
        }
    });

    Ok(ProxyHandle {
        shutdown: Some(shutdown_tx),
        listen_addr,
        stats,
    })
}

async fn handle_client(
    client: TcpStream,
    upstream: SocketAddr,
    config: Arc<LossyConfig>,
    stats: Arc<LossyStats>,
) {
    let drop_connect = {
        let mut rng = rand::thread_rng();
        rng.gen::<f64>() < config.drop_connect_probability
    };
    if drop_connect {
        stats.dropped_on_accept.fetch_add(1, Ordering::Relaxed);
        // Reset without dialing upstream.
        drop(client);
        return;
    }

    let upstream = match TcpStream::connect(upstream).await {
        Ok(s) => s,
        Err(_) => return,
    };
    stats.upstream_ok.fetch_add(1, Ordering::Relaxed);

    let (client_r, client_w) = client.into_split();
    let (up_r, up_w) = upstream.into_split();

    let c1 = config.clone();
    let s1 = stats.clone();
    let c2 = config.clone();
    let s2 = stats.clone();

    let a = tokio::spawn(async move { pump(client_r, up_w, c1, s1).await });
    let b = tokio::spawn(async move { pump(up_r, client_w, c2, s2).await });
    let _ = tokio::join!(a, b);
}

async fn pump<R, W>(
    mut reader: R,
    mut writer: W,
    config: Arc<LossyConfig>,
    stats: Arc<LossyStats>,
) -> io::Result<()>
where
    R: AsyncReadExt + Unpin,
    W: AsyncWriteExt + Unpin,
{
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        let n = reader.read(&mut buf).await?;
        if n == 0 {
            return Ok(());
        }
        // Sample RNG before any `.await` so the future stays `Send` (ThreadRng is not).
        let (drop_chunk, wait) = {
            let mut rng = rand::thread_rng();
            let drop_chunk = rng.gen::<f64>() < config.drop_chunk_probability;
            let jitter = if config.delay_jitter.is_zero() {
                Duration::ZERO
            } else {
                Duration::from_micros(rng.gen_range(0..=config.delay_jitter.as_micros() as u64))
            };
            (drop_chunk, config.delay + jitter)
        };
        if drop_chunk {
            stats.chunks_dropped.fetch_add(1, Ordering::Relaxed);
            return Err(io::Error::new(
                io::ErrorKind::ConnectionReset,
                "lossy_proxy: simulated chunk drop",
            ));
        }
        if !wait.is_zero() {
            sleep(wait).await;
        }
        writer.write_all(&buf[..n]).await?;
        stats.chunks_forwarded.fetch_add(1, Ordering::Relaxed);
        stats
            .bytes_forwarded
            .fetch_add(n as u64, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn delay_increases_round_trip() {
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up_addr = upstream.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = upstream.accept().await.unwrap();
            let mut buf = [0u8; 4];
            sock.read_exact(&mut buf).await.unwrap();
            sock.write_all(&buf).await.unwrap();
        });

        let proxy = start_lossy_proxy(
            "127.0.0.1:0".parse().unwrap(),
            up_addr,
            LossyConfig {
                delay: Duration::from_millis(40),
                ..LossyConfig::default()
            },
        )
        .await
        .unwrap();

        let t0 = std::time::Instant::now();
        let mut client = TcpStream::connect(proxy.listen_addr).await.unwrap();
        client.write_all(b"ping").await.unwrap();
        let mut buf = [0u8; 4];
        client.read_exact(&mut buf).await.unwrap();
        let elapsed = t0.elapsed();
        assert_eq!(&buf, b"ping");
        // Two one-way delays (request + response) ≈ 80ms; allow slack.
        assert!(
            elapsed >= Duration::from_millis(60),
            "expected delay, got {elapsed:?}"
        );
    }

    #[tokio::test]
    async fn connect_drop_probability_registers() {
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up_addr = upstream.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = upstream.accept().await else {
                    break;
                };
                let mut buf = [0u8; 1];
                let _ = sock.read(&mut buf).await;
            }
        });

        let proxy = start_lossy_proxy(
            "127.0.0.1:0".parse().unwrap(),
            up_addr,
            LossyConfig {
                drop_connect_probability: 1.0,
                ..LossyConfig::default()
            },
        )
        .await
        .unwrap();

        for _ in 0..5 {
            if let Ok(mut c) = TcpStream::connect(proxy.listen_addr).await {
                let _ = c.write_all(b"x").await;
            }
            sleep(Duration::from_millis(20)).await;
        }
        sleep(Duration::from_millis(50)).await;
        let snap = proxy.stats.snapshot();
        assert!(snap.accepted >= 1);
        assert_eq!(snap.dropped_on_accept, snap.accepted);
        assert_eq!(snap.upstream_ok, 0);
    }
}
