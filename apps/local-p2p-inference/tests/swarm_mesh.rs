//! Drone-mesh style stress tests using the userspace lossy TCP proxy.
//!
//! These tests stay root-free for CI:
//! 1. Discovery: SwarmNL main dials helper *through* a delayed/lossy proxy.
//! 2. "Layer-split inference" stand-in: multi round-trip RPC-like exchange
//!    through the same proxy (no llama.cpp binary required).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use local_p2p_inference::lossy_proxy::{start_lossy_proxy, LossyConfig};
use local_p2p_inference::protocol::{HelperAnnounce, TOPIC};
use swarm_nl::core::{AppData, AppResponse, CoreBuilder, NetworkEvent};
use swarm_nl::setup::BootstrapConfig;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

/// SwarmNL helper listens here; main dials the *proxy* instead.
const HELPER_TCP: u16 = 49210;
const HELPER_UDP: u16 = 49211;
const MAIN_TCP: u16 = 49220;
const MAIN_UDP: u16 = 49221;

#[tokio::test]
async fn discovery_survives_high_latency_proxy() {
    let result = timeout(Duration::from_secs(60), async {
        let config_helper = BootstrapConfig::new()
            .with_tcp(HELPER_TCP)
            .with_udp(HELPER_UDP);
        let mut helper = CoreBuilder::with_config(config_helper)
            .build()
            .await
            .expect("helper build");

        let mut helper_peer_id = String::new();
        for _ in 0..20 {
            if let Some(NetworkEvent::NewListenAddr { local_peer_id, .. }) =
                helper.next_event().await
            {
                helper_peer_id = local_peer_id.to_string();
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(!helper_peer_id.is_empty());

        // Proxy in front of helper's SwarmNL TCP port with ~75ms each way.
        let proxy = start_lossy_proxy(
            "127.0.0.1:0".parse().unwrap(),
            format!("127.0.0.1:{HELPER_TCP}").parse().unwrap(),
            LossyConfig {
                delay: Duration::from_millis(75),
                delay_jitter: Duration::from_millis(25),
                drop_connect_probability: 0.0,
                drop_chunk_probability: 0.0,
            },
        )
        .await
        .expect("proxy");
        let proxy_port = proxy.listen_addr.port();

        let mut bootnodes = HashMap::new();
        bootnodes.insert(
            helper_peer_id.clone(),
            format!("/ip4/127.0.0.1/tcp/{proxy_port}"),
        );
        let config_main = BootstrapConfig::new()
            .with_tcp(MAIN_TCP)
            .with_udp(MAIN_UDP)
            .with_bootnodes(bootnodes);
        let mut main = CoreBuilder::with_config(config_main)
            .build()
            .await
            .expect("main build");
        while main.next_event().await.is_some() {
            tokio::time::sleep(Duration::from_millis(50)).await;
            if main.next_event().await.is_none() {
                break;
            }
        }

        assert!(matches!(
            helper
                .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
                .await,
            Ok(AppResponse::GossipsubJoinSuccess)
        ));
        assert!(matches!(
            main.query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
                .await,
            Ok(AppResponse::GossipsubJoinSuccess)
        ));

        // Mesh + delayed dial: wait longer than the lossless integration test.
        tokio::time::sleep(Duration::from_secs(8)).await;

        let announce = HelperAnnounce {
            peer_id: helper_peer_id.clone(),
            rpc_host: "127.0.0.1".into(),
            rpc_port: 50152,
            free_ram_mb: Some(2048),
            free_vram_mb: None,
        };
        let payload = announce.encode();

        let t0 = Instant::now();
        let mut learned = None;
        for attempt in 0..50 {
            let _ = helper
                .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
                .await;
            let _ = helper
                .query_network(AppData::GossipsubBroadcastMessage {
                    topic: TOPIC.to_string(),
                    message: vec![payload.clone()],
                })
                .await;

            for _ in 0..15 {
                if let Some(NetworkEvent::GossipsubIncomingMessageHandled { data, .. }) =
                    main.next_event().await
                {
                    for msg in data {
                        if let Some(a) = HelperAnnounce::decode(&msg) {
                            learned = Some(a);
                            break;
                        }
                    }
                }
                if learned.is_some() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if learned.is_some() {
                break;
            }
            if attempt % 2 == 1 {
                let _ = main
                    .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
                    .await;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }

        let learned = learned.expect("main should learn helper announce over delayed link");
        assert_eq!(learned.rpc_endpoint(), "127.0.0.1:50152");
        let elapsed = t0.elapsed();
        // Sanity: we waited for mesh already; discovery loop should finish well under timeout.
        assert!(
            elapsed < Duration::from_secs(45),
            "discovery too slow under delay: {elapsed:?}"
        );
        let snap = proxy.stats.snapshot();
        assert!(
            snap.bytes_forwarded > 0,
            "proxy should have forwarded SwarmNL bytes"
        );
    })
    .await;

    assert!(result.is_ok(), "discovery_survives_high_latency_proxy timed out");
}

#[tokio::test]
async fn inference_standin_degrades_under_packet_drops() {
    let result = timeout(Duration::from_secs(30), async {
        // Mock "RPC worker": length-prefixed echo (stand-in for layer activations).
        let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let up_addr = upstream.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = upstream.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut len_buf = [0u8; 4];
                    loop {
                        if sock.read_exact(&mut len_buf).await.is_err() {
                            break;
                        }
                        let n = u32::from_be_bytes(len_buf) as usize;
                        let mut body = vec![0u8; n];
                        if sock.read_exact(&mut body).await.is_err() {
                            break;
                        }
                        // Pretend this is a layer activation blob coming back.
                        if sock.write_all(&len_buf).await.is_err() {
                            break;
                        }
                        if sock.write_all(&body).await.is_err() {
                            break;
                        }
                    }
                });
            }
        });

        async fn round_trips(addr: std::net::SocketAddr, n: usize) -> usize {
            let mut ok = 0;
            for i in 0..n {
                let payload = format!("activation-chunk-{i}").into_bytes();
                let res = timeout(Duration::from_secs(2), async {
                    let mut s = TcpStream::connect(addr).await?;
                    let len = (payload.len() as u32).to_be_bytes();
                    s.write_all(&len).await?;
                    s.write_all(&payload).await?;
                    let mut len_buf = [0u8; 4];
                    s.read_exact(&mut len_buf).await?;
                    let m = u32::from_be_bytes(len_buf) as usize;
                    let mut out = vec![0u8; m];
                    s.read_exact(&mut out).await?;
                    anyhow::Ok(out == payload)
                })
                .await;
                if matches!(res, Ok(Ok(true))) {
                    ok += 1;
                }
            }
            ok
        }

        // Baseline: clean proxy.
        let clean = start_lossy_proxy(
            "127.0.0.1:0".parse().unwrap(),
            up_addr,
            LossyConfig::default(),
        )
        .await
        .unwrap();
        const N: usize = 40;
        let clean_ok = round_trips(clean.listen_addr, N).await;
        assert_eq!(clean_ok, N, "clean proxy should deliver all RPC stand-in trips");

        // Lossy: many connect drops + occasional mid-stream resets.
        let lossy = start_lossy_proxy(
            "127.0.0.1:0".parse().unwrap(),
            up_addr,
            LossyConfig {
                delay: Duration::from_millis(15),
                delay_jitter: Duration::from_millis(15),
                drop_connect_probability: 0.45,
                drop_chunk_probability: 0.2,
            },
        )
        .await
        .unwrap();
        let lossy_ok = round_trips(lossy.listen_addr, N).await;
        let snap = lossy.stats.snapshot();
        let clean_rate = clean_ok as f64 / N as f64;
        let lossy_rate = lossy_ok as f64 / N as f64;
        assert!(
            lossy_rate < clean_rate - 0.15,
            "expected lower success rate under loss (lossy={lossy_ok}/{N}={lossy_rate:.2}, clean={clean_ok}/{N}={clean_rate:.2})"
        );
        assert!(
            snap.dropped_on_accept > 0 || snap.chunks_dropped > 0,
            "proxy should have recorded drops: {snap:?}"
        );
        // Still some progress — total blackhole would be a different failure mode.
        assert!(
            lossy_ok > 0,
            "even under loss, some RPC stand-in round-trips should succeed"
        );
    })
    .await;

    assert!(
        result.is_ok(),
        "inference_standin_degrades_under_packet_drops timed out"
    );
}

/// Helper dies mid "forward pass": llama.cpp cannot resume in-flight, but the
/// coordination layer re-discovers survivors and retries the whole request.
#[tokio::test]
async fn helper_drop_mid_pass_rediscover_and_retry_answers() {
    use local_p2p_inference::failover::{retry_until_answered, ForwardFut, ForwardPass};
    use std::net::SocketAddr;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use tokio::sync::Mutex;

    let result = timeout(Duration::from_secs(45), async {
        /// Echo helper; if `die_mid_pass` is set, reset after reading the first chunk.
        async fn spawn_echo_helper(die_mid_pass: bool) -> SocketAddr {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                loop {
                    let Ok((mut sock, _)) = listener.accept().await else {
                        break;
                    };
                    tokio::spawn(async move {
                        let mut len_buf = [0u8; 4];
                        // First chunk
                        if sock.read_exact(&mut len_buf).await.is_err() {
                            return;
                        }
                        let n = u32::from_be_bytes(len_buf) as usize;
                        let mut body = vec![0u8; n];
                        if sock.read_exact(&mut body).await.is_err() {
                            return;
                        }
                        if die_mid_pass {
                            // Drop before responding — mid forward pass.
                            drop(sock);
                            return;
                        }
                        let _ = sock.write_all(&len_buf).await;
                        let _ = sock.write_all(&body).await;
                        // Second chunk
                        if sock.read_exact(&mut len_buf).await.is_err() {
                            return;
                        }
                        let n2 = u32::from_be_bytes(len_buf) as usize;
                        let mut body2 = vec![0u8; n2];
                        if sock.read_exact(&mut body2).await.is_err() {
                            return;
                        }
                        let _ = sock.write_all(&len_buf).await;
                        let _ = sock.write_all(&body2).await;
                    });
                }
            });
            addr
        }

        let helper_a = spawn_echo_helper(true).await; // dies mid-pass
        let helper_b = spawn_echo_helper(false).await; // healthy

        let a_dead = Arc::new(AtomicBool::new(false));
        let book: Arc<Mutex<Vec<HelperAnnounce>>> = Arc::new(Mutex::new(vec![
            HelperAnnounce {
                peer_id: "helper-a".into(),
                rpc_host: "127.0.0.1".into(),
                rpc_port: helper_a.port(),
                free_ram_mb: None,
                free_vram_mb: None,
            },
            HelperAnnounce {
                peer_id: "helper-b".into(),
                rpc_host: "127.0.0.1".into(),
                rpc_port: helper_b.port(),
                free_ram_mb: None,
                free_vram_mb: None,
            },
        ]));

        struct MockLlama {
            a_port: u16,
            a_dead: Arc<AtomicBool>,
        }

        impl ForwardPass for MockLlama {
            fn run<'a>(&'a self, prompt: &'a str, rpc_endpoints: &'a [String]) -> ForwardFut<'a> {
                let a_port = self.a_port;
                let a_dead = self.a_dead.clone();
                Box::pin(async move {
                    if rpc_endpoints.is_empty() {
                        return Ok(format!("LOCAL_ANSWER:{prompt}"));
                    }
                    // Prefer helper-a while gossip still lists it (tensor-split
                    // still targeting that device). After rediscovery removes A,
                    // fall back to whatever remains.
                    let chosen = rpc_endpoints
                        .iter()
                        .find(|e| e.ends_with(&format!(":{a_port}")))
                        .unwrap_or(&rpc_endpoints[0]);
                    let addr: SocketAddr = chosen
                        .parse()
                        .map_err(|e| anyhow::anyhow!("bad rpc addr: {e}"))?;
                    let mut s = TcpStream::connect(addr).await?;
                    let p = prompt.as_bytes();
                    s.write_all(&(p.len() as u32).to_be_bytes()).await?;
                    s.write_all(p).await?;
                    let mut len_buf = [0u8; 4];
                    s.read_exact(&mut len_buf).await.map_err(|e| {
                        if addr.port() == a_port {
                            a_dead.store(true, Ordering::SeqCst);
                        }
                        anyhow::anyhow!("rpc connection dropped mid forward pass: {e}")
                    })?;
                    let n = u32::from_be_bytes(len_buf) as usize;
                    let mut out = vec![0u8; n];
                    s.read_exact(&mut out).await?;
                    let tag = b"layer-tail";
                    s.write_all(&(tag.len() as u32).to_be_bytes()).await?;
                    s.write_all(tag).await?;
                    s.read_exact(&mut len_buf).await?;
                    let m = u32::from_be_bytes(len_buf) as usize;
                    let mut out2 = vec![0u8; m];
                    s.read_exact(&mut out2).await?;
                    Ok(format!(
                        "ANSWER:{} via {}",
                        String::from_utf8_lossy(&out),
                        chosen
                    ))
                })
            }
        }

        let forward = MockLlama {
            a_port: helper_a.port(),
            a_dead: a_dead.clone(),
        };

        let book_discover = book.clone();
        let a_dead_d = a_dead.clone();
        let report = retry_until_answered(
            "clinic note summary",
            &forward,
            || {
                let book = book_discover.clone();
                let a_dead = a_dead_d.clone();
                async move {
                    let mut g = book.lock().await;
                    // Simulate gossip: once A is known dead, stop announcing it.
                    if a_dead.load(Ordering::SeqCst) {
                        g.retain(|a| a.peer_id != "helper-a");
                    }
                    Ok(g.clone())
                }
            },
            4,
        )
        .await
        .expect("should answer after rediscovery/retry");

        assert!(
            report.answer.contains("ANSWER:clinic note summary"),
            "expected completion reflecting the prompt, got {}",
            report.answer
        );
        assert!(
            report.attempts >= 2,
            "expected retry after mid-pass drop, attempts={}",
            report.attempts
        );
        assert!(
            report
                .endpoints_used
                .iter()
                .any(|e| e.ends_with(&format!(":{}", helper_b.port()))),
            "success should use surviving helper-b: {:?}",
            report.endpoints_used
        );
        assert!(
            !report
                .endpoints_used
                .iter()
                .any(|e| e.ends_with(&format!(":{}", helper_a.port()))),
            "success must not list dropped helper-a: {:?}",
            report.endpoints_used
        );
    })
    .await;

    assert!(
        result.is_ok(),
        "helper_drop_mid_pass_rediscover_and_retry_answers timed out: {result:?}"
    );
}
