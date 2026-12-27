//! Two in-process SwarmNL nodes: helper announces RPC addr; main learns it.

use std::collections::HashMap;
use std::time::Duration;

use local_p2p_inference::protocol::{HelperAnnounce, TOPIC};
use swarm_nl::core::{AppData, AppResponse, CoreBuilder, NetworkEvent};
use swarm_nl::setup::BootstrapConfig;

#[tokio::test]
async fn main_learns_helper_rpc_address() {
    let result = tokio::time::timeout(Duration::from_secs(45), async {
        // Test ports: 49000 + (test_index * 100) + (node_index * 10)
        // test_index 0 → helper 49000/49001, main 49010/49011
        let config_helper = BootstrapConfig::new().with_tcp(49000).with_udp(49001);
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
            } else {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            if !helper_peer_id.is_empty() {
                break;
            }
        }
        assert!(!helper_peer_id.is_empty(), "helper should expose a PeerId");

        let mut bootnodes = HashMap::new();
        bootnodes.insert(
            helper_peer_id.clone(),
            format!("/ip4/127.0.0.1/tcp/{}", 49000),
        );
        let config_main = BootstrapConfig::new()
            .with_tcp(49010)
            .with_udp(49011)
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

        let join_h = helper
            .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
            .await;
        assert!(
            matches!(join_h, Ok(AppResponse::GossipsubJoinSuccess)),
            "helper join: {join_h:?}"
        );
        let join_m = main
            .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
            .await;
        assert!(
            matches!(join_m, Ok(AppResponse::GossipsubJoinSuccess)),
            "main join: {join_m:?}"
        );

        // Gossipsub mesh needs a few seconds before broadcasts stick.
        tokio::time::sleep(Duration::from_secs(5)).await;

        let announce = HelperAnnounce {
            peer_id: helper_peer_id.clone(),
            rpc_host: "127.0.0.1".into(),
            rpc_port: 50152,
            free_ram_mb: Some(4096),
            free_vram_mb: None,
        };
        let payload = announce.encode();

        let mut learned: Option<HelperAnnounce> = None;
        for attempt in 0..40 {
            let _ = helper
                .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
                .await;
            let broadcast = AppData::GossipsubBroadcastMessage {
                topic: TOPIC.to_string(),
                message: vec![payload.clone()],
            };
            let _ = helper.query_network(broadcast).await;

            for _ in 0..20 {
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
            // Re-join on main periodically (one-way mesh workaround).
            if attempt % 2 == 1 {
                let _ = main
                    .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
                    .await;
            }
            tokio::time::sleep(Duration::from_millis(400)).await;
        }

        let learned = learned.expect("main should learn helper RPC announce");
        assert_eq!(learned.rpc_host, "127.0.0.1");
        assert_eq!(learned.rpc_port, 50152);
        assert_eq!(learned.rpc_endpoint(), "127.0.0.1:50152");
        assert_eq!(learned.peer_id, helper_peer_id);
    })
    .await;

    assert!(result.is_ok(), "integration test timed out");
}

#[tokio::test]
async fn helper_learns_coordinator_heartbeat() {
    use local_p2p_inference::protocol::CoordinatorBeat;

    let result = tokio::time::timeout(Duration::from_secs(45), async {
        let config_main = BootstrapConfig::new().with_tcp(49020).with_udp(49021);
        let mut main = CoreBuilder::with_config(config_main)
            .build()
            .await
            .expect("main build");

        let mut main_peer_id = String::new();
        for _ in 0..20 {
            if let Some(NetworkEvent::NewListenAddr { local_peer_id, .. }) = main.next_event().await
            {
                main_peer_id = local_peer_id.to_string();
            } else {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            if !main_peer_id.is_empty() {
                break;
            }
        }
        assert!(!main_peer_id.is_empty(), "main should expose a PeerId");

        let mut bootnodes = HashMap::new();
        bootnodes.insert(
            main_peer_id.clone(),
            format!("/ip4/127.0.0.1/tcp/{}", 49020),
        );
        let config_helper = BootstrapConfig::new()
            .with_tcp(49030)
            .with_udp(49031)
            .with_bootnodes(bootnodes);
        let mut helper = CoreBuilder::with_config(config_helper)
            .build()
            .await
            .expect("helper build");

        while helper.next_event().await.is_some() {
            tokio::time::sleep(Duration::from_millis(50)).await;
            if helper.next_event().await.is_none() {
                break;
            }
        }

        let join_m = main
            .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
            .await;
        assert!(
            matches!(join_m, Ok(AppResponse::GossipsubJoinSuccess)),
            "main join: {join_m:?}"
        );
        let join_h = helper
            .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
            .await;
        assert!(
            matches!(join_h, Ok(AppResponse::GossipsubJoinSuccess)),
            "helper join: {join_h:?}"
        );

        tokio::time::sleep(Duration::from_secs(5)).await;

        let beat = CoordinatorBeat::new(main_peer_id.clone());
        let payload = beat.encode();
        let mut learned: Option<CoordinatorBeat> = None;
        for attempt in 0..40 {
            let _ = main
                .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
                .await;
            let broadcast = AppData::GossipsubBroadcastMessage {
                topic: TOPIC.to_string(),
                message: vec![payload.clone()],
            };
            let _ = main.query_network(broadcast).await;

            for _ in 0..20 {
                if let Some(NetworkEvent::GossipsubIncomingMessageHandled { data, .. }) =
                    helper.next_event().await
                {
                    for msg in data {
                        if let Some(b) = CoordinatorBeat::decode(&msg) {
                            learned = Some(b);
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
                let _ = helper
                    .query_network(AppData::GossipsubJoinNetwork(TOPIC.to_string()))
                    .await;
            }
            tokio::time::sleep(Duration::from_millis(400)).await;
        }

        let learned = learned.expect("helper should learn coordinator heartbeat");
        assert_eq!(learned.peer_id, main_peer_id);
        assert_eq!(learned.role, "main");
    })
    .await;

    assert!(result.is_ok(), "coordinator heartbeat test timed out");
}
