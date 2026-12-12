//! Connecting to a server and working out what it is.

use crate::config::ServerProfile;
use softether_api::types::{ServerInfo, ServerType};
use softether_api::{ApiError, Client, ClientConfig};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerKind {
    Standalone,
    ClusterController,
    ClusterMember,
    Bridge,
}

impl ServerKind {
    pub fn label(self) -> &'static str {
        match self {
            ServerKind::Standalone => "Standalone server",
            ServerKind::ClusterController => "Cluster controller",
            ServerKind::ClusterMember => "Cluster member",
            ServerKind::Bridge => "VPN Bridge",
        }
    }
}

/// Server capabilities from `GetCaps` (`name` → value).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Capabilities(pub HashMap<String, u32>);

impl Capabilities {
    /// True if the capability exists and is non-zero.
    pub fn has(&self, name: &str) -> bool {
        self.0.get(name).is_some_and(|v| *v != 0)
    }
    pub fn value(&self, name: &str) -> u32 {
        self.0.get(name).copied().unwrap_or(0)
    }
}

/// A connected server.
#[derive(Debug, Clone)]
pub struct Session {
    pub profile: ServerProfile,
    pub client: Client,
    pub info: ServerInfo,
    pub caps: Capabilities,
    pub kind: ServerKind,
}

impl Session {
    pub fn hub_admin(&self) -> Option<&str> {
        self.profile.hub.as_deref().filter(|h| !h.is_empty())
    }
}

pub fn detect_kind(info: &ServerInfo, caps: &Capabilities) -> ServerKind {
    if caps.has("b_bridge") {
        ServerKind::Bridge
    } else if info.server_type == ServerType::FARM_CONTROLLER {
        ServerKind::ClusterController
    } else if info.server_type == ServerType::FARM_MEMBER {
        ServerKind::ClusterMember
    } else {
        ServerKind::Standalone
    }
}

/// Connects and reads server info and capabilities.
pub async fn connect(
    profile: &ServerProfile,
    password: &str,
    proxy_password: &str,
    rt: tokio::runtime::Handle,
) -> Result<Session, ApiError> {
    let cfg = ClientConfig {
        proxy: profile.proxy(proxy_password),
        hub: profile.hub.clone().filter(|h| !h.is_empty()),
        password: password.to_string(),
        pinned_fingerprint: profile.pinned_fingerprint.clone(),
        ..ClientConfig::new(profile.host.clone(), profile.port)
    };
    let client = Client::new(cfg, rt)?;
    let info = client.get_server_info().await?;
    let caps = Capabilities(
        client
            .get_caps()
            .await?
            .caps_list
            .into_iter()
            .map(|c| (c.caps_name, c.caps_value))
            .collect(),
    );
    let mut caps = caps;
    // Only VPN Gate builds answer GetVgsConfig; the official manager hides the page otherwise.
    if client.get_vgs_config().await.is_ok() {
        caps.0.insert("vpnsmgr_vgs".into(), 1);
    }
    let kind = detect_kind(&info, &caps);
    Ok(Session {
        profile: profile.clone(),
        client,
        info,
        caps,
        kind,
    })
}

/// The pages of the server and hub views.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    // Server
    Dashboard,
    Hubs,
    Listeners,
    Connections,
    // Hub
    Users,
    Groups,
    Sessions,
    AccessList,
    SecureNat,
    Cascades,
    Tables,
}

/// Whether `page` applies to this kind of server and login.
pub fn page_visible(kind: ServerKind, hub_admin: bool, page: Page) -> bool {
    use Page::*;
    if hub_admin && matches!(page, Hubs | Listeners | Connections) {
        return false;
    }
    match kind {
        ServerKind::Standalone | ServerKind::ClusterController => true,
        // A cluster member's users, groups and access lists live on the controller.
        ServerKind::ClusterMember => !matches!(page, Users | Groups | AccessList),
        // A bridge has one fixed hub ("BRIDGE") and no user database.
        ServerKind::Bridge => !matches!(page, Hubs | Users | Groups | AccessList),
    }
}

/// Whether hubs can be created or deleted here.
pub fn can_create_delete_hubs(kind: ServerKind, hub_admin: bool) -> bool {
    !hub_admin && matches!(kind, ServerKind::Standalone | ServerKind::ClusterController)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use softether_api::test_util::{MockResponse, mock_rpc, mock_server};

    fn info(server_type: u32) -> serde_json::Value {
        json!({"ServerProductName_str": "SoftEther VPN Server (64 bit)", "ServerType_u32": server_type})
    }

    fn caps(list: &[(&str, u32)]) -> serde_json::Value {
        json!({"CapsList": list.iter().map(|(n, v)| json!({"CapsName_str": n, "CapsValue_u32": v})).collect::<Vec<_>>()})
    }

    async fn connect_with(
        info: serde_json::Value,
        caps: serde_json::Value,
    ) -> Result<Session, ApiError> {
        let (s, calls) = mock_rpc([("GetServerInfo", info), ("GetCaps", caps)].into()).await;
        let mut p = ServerProfile::new("127.0.0.1");
        p.port = s.port;
        p.pinned_fingerprint = Some(s.fingerprint);
        let r = connect(&p, "pw", "", tokio::runtime::Handle::current()).await;
        if r.is_ok() {
            let order: Vec<String> = calls.lock().unwrap().iter().map(|c| c.0.clone()).collect();
            assert_eq!(order, ["GetServerInfo", "GetCaps", "GetVgsConfig"]);
        }
        r
    }

    #[tokio::test]
    async fn connect_detects_standalone() {
        let s = connect_with(info(0), caps(&[("b_support_securenat", 1)]))
            .await
            .unwrap();
        assert_eq!(s.kind, ServerKind::Standalone);
        assert!(s.caps.has("b_support_securenat"));
        assert!(!s.caps.has("b_bridge"));
        assert_eq!(s.info.server_product_name, "SoftEther VPN Server (64 bit)");
    }

    #[tokio::test]
    async fn connect_detects_bridge() {
        let s = connect_with(info(0), caps(&[("b_bridge", 1)]))
            .await
            .unwrap();
        assert_eq!(s.kind, ServerKind::Bridge);
    }

    #[tokio::test]
    async fn connect_detects_cluster_member() {
        let s = connect_with(info(2), caps(&[])).await.unwrap();
        assert_eq!(s.kind, ServerKind::ClusterMember);
        let s = connect_with(info(1), caps(&[])).await.unwrap();
        assert_eq!(s.kind, ServerKind::ClusterController);
    }

    #[tokio::test]
    async fn connect_auth_failed() {
        let s = mock_server(|_, _| async { MockResponse::new(401, "<html>no</html>") }).await;
        let mut p = ServerProfile::new("127.0.0.1");
        p.port = s.port;
        p.pinned_fingerprint = Some(s.fingerprint);
        let err = connect(&p, "pw", "", tokio::runtime::Handle::current())
            .await
            .unwrap_err();
        assert_eq!(err, ApiError::AuthFailed);
    }

    #[test]
    fn page_visibility_table() {
        use Page::*;
        use ServerKind::*;
        let all = [
            Dashboard,
            Hubs,
            Listeners,
            Connections,
            Users,
            Groups,
            Sessions,
            AccessList,
            SecureNat,
            Cascades,
            Tables,
        ];
        for p in all {
            assert!(page_visible(Standalone, false, p), "{p:?}");
            assert!(page_visible(ClusterController, false, p), "{p:?}");
        }
        let bridge: Vec<Page> = all
            .into_iter()
            .filter(|p| page_visible(Bridge, false, *p))
            .collect();
        assert_eq!(
            bridge,
            [
                Dashboard,
                Listeners,
                Connections,
                Sessions,
                SecureNat,
                Cascades,
                Tables
            ]
        );
        for p in [Users, Groups, AccessList] {
            assert!(!page_visible(ClusterMember, false, p), "{p:?}");
        }
        assert!(page_visible(ClusterMember, false, Sessions));
        for p in [Hubs, Listeners, Connections] {
            assert!(!page_visible(Standalone, true, p), "{p:?}");
        }
        assert!(page_visible(Standalone, true, Users));
        assert!(page_visible(Standalone, true, Dashboard));
        assert!(!can_create_delete_hubs(ClusterMember, false));
        assert!(!can_create_delete_hubs(Standalone, true));
        assert!(can_create_delete_hubs(Standalone, false));
    }
}
