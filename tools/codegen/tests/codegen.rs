use codegen::emit::{emit_methods, emit_schema, emit_types};
use codegen::parse::{parse_methods, parse_types, snake_case};

const TYPES: &str = include_str!("fixtures/types.cs");
const METHODS: &str = include_str!("fixtures/methods.cs");

#[test]
fn parses_enum() {
    let m = parse_types(TYPES);
    let e = m
        .enums
        .iter()
        .find(|e| e.cs_name == "VpnRpcHubType")
        .unwrap();
    assert_eq!(e.rust_name, "HubType");
    let v: Vec<(&str, u32)> = e
        .variants
        .iter()
        .map(|v| (v.name.as_str(), v.value))
        .collect();
    assert_eq!(
        v,
        [("Standalone", 0), ("FarmStatic", 1), ("FarmDynamic", 2)]
    );
    assert_eq!(e.doc.as_deref(), Some("Type of Virtual Hub"));
}

#[test]
fn parses_class_with_json_property() {
    let m = parse_types(TYPES);
    let c = m
        .classes
        .iter()
        .find(|c| c.rust_name == "EnumHubItem")
        .unwrap();
    let f = c
        .fields
        .iter()
        .find(|f| f.json_name == "Recv.BroadcastBytes_u64")
        .unwrap();
    assert_eq!(f.rust_name, "recv_broadcast_bytes");
    assert_eq!(f.rust_type, "u64");
    assert_eq!(f.doc.as_deref(), Some("Broadcast bytes (Recv)"));
    let ty = |n: &str| {
        c.fields
            .iter()
            .find(|f| f.rust_name == n)
            .unwrap()
            .rust_type
            .clone()
    };
    assert_eq!(ty("hub_name"), "String");
    assert_eq!(ty("hub_type"), "HubType");
    assert_eq!(ty("last_comm_time"), "Dt");
    assert_eq!(ty("cert"), "Bin");
    assert_eq!(ty("ports"), "Vec<u32>");
    assert_eq!(ty("type_"), "String");
}

#[test]
fn parses_array_field() {
    let m = parse_types(TYPES);
    let c = m.classes.iter().find(|c| c.rust_name == "EnumHub").unwrap();
    let f = c.fields.iter().find(|f| f.json_name == "HubList").unwrap();
    assert_eq!(f.rust_name, "hub_list");
    assert_eq!(f.rust_type, "Vec<EnumHubItem>");
}

#[test]
fn suffix_kept_on_collision() {
    let m = parse_types(TYPES);
    let c = m.classes.iter().find(|c| c.rust_name == "Collide").unwrap();
    let names: Vec<&str> = c.fields.iter().map(|f| f.rust_name.as_str()).collect();
    assert_eq!(names, ["name_str", "name_utf", "online"]);
}

#[test]
fn prefix_clash_gets_item_suffix() {
    let m = parse_types(TYPES);
    let c = m
        .classes
        .iter()
        .find(|c| c.cs_name == "VpnRpcAdminOption")
        .unwrap();
    assert_eq!(c.rust_name, "AdminOption");
    assert_eq!(c.fields[0].rust_type, "Vec<AdminOptionItem>");
    assert!(m.classes.iter().any(|c| c.rust_name == "AdminOptionItem"));
}

#[test]
fn vpn_prefix_dropped() {
    let m = parse_types(TYPES);
    assert!(m.classes.iter().any(|c| c.rust_name == "Access"));
}

#[test]
fn parses_method() {
    let ms = parse_methods(METHODS);
    assert_eq!(ms.len(), 4, "sync wrappers are skipped");
    let m = &ms[0];
    assert_eq!(m.method, "EnumHub");
    assert_eq!(m.rust_name, "enum_hub");
    assert_eq!(m.param.as_deref(), Some("EnumHub"));
    assert_eq!(m.ret, "EnumHub");
    assert_eq!(
        m.doc.as_deref(),
        Some("Get List of Virtual Hubs. Use this to get a list of existing Virtual Hubs.")
    );
}

#[test]
fn parses_parameterless_method() {
    let ms = parse_methods(METHODS);
    let m = ms.iter().find(|m| m.method == "GetCaps").unwrap();
    assert_eq!(m.param, None);
    assert_eq!(m.ret, "Capslist");
}

#[test]
fn snake_case_acronyms() {
    assert_eq!(snake_case("GetSecureNATOption"), "get_secure_nat_option");
    assert_eq!(snake_case("EnumDHCP"), "enum_dhcp");
    assert_eq!(snake_case("DeleteIpTable"), "delete_ip_table");
    assert_eq!(snake_case("SetIPsecServices"), "set_ipsec_services");
    assert_eq!(
        snake_case("GetOpenVpnSstpConfig"),
        "get_open_vpn_sstp_config"
    );
    assert_eq!(snake_case("L2TP_Raw"), "l2tp_raw");
    assert_eq!(snake_case("policy:Access"), "policy_access");
    assert_eq!(snake_case("GetDDnsClientStatus"), "get_ddns_client_status");
    let ms = parse_methods(METHODS);
    assert!(ms.iter().any(|m| m.rust_name == "get_secure_nat_option"));
    assert!(ms.iter().any(|m| m.rust_name == "enum_dhcp"));
}

#[test]
fn emits_compilable_shapes() {
    let types = emit_types(&parse_types(TYPES));
    assert!(types.contains("pub struct HubType(pub u32);"));
    assert!(types.contains("pub const FARM_STATIC: Self = Self(1);"));
    assert!(types.contains("#[serde(rename = \"Recv.BroadcastBytes_u64\")]"));
    assert!(types.contains("pub recv_broadcast_bytes: u64,"));
    assert!(types.contains(
        "#[serde(flatten, skip_serializing_if = \"serde_json::Map::is_empty\")]\n    pub extra: serde_json::Map<String, serde_json::Value>,"
    ));
    assert!(types.contains("#[serde(rename = \"Type_str\")]\n    pub type_: String,"));
    let methods = emit_methods(&parse_methods(METHODS));
    assert!(
        methods
            .contains("pub async fn enum_hub(&self, req: &EnumHub) -> Result<EnumHub, ApiError>")
    );
    assert!(methods.contains("pub async fn get_caps(&self) -> Result<Capslist, ApiError>"));
    assert!(methods.contains("self.call(\"GetCaps\", &Capslist::default()).await"));
}

#[test]
fn emits_schema_tables() {
    let schema = emit_schema(&parse_types(TYPES), &parse_methods(METHODS));
    assert!(schema.contains(r#"TypeSchema { name: "EnumHub", fields: &[FieldSchema { json: "NumHub_u32", ty: "u32" }, FieldSchema { json: "HubList", ty: "Vec<EnumHubItem>" }] }"#), "{schema}");
    assert!(schema.contains(
        r#"MethodSchema { name: "EnumHub", param: Some("EnumHub"), result: "EnumHub" }"#
    ));
    assert!(
        schema.contains(r#"MethodSchema { name: "GetCaps", param: None, result: "Capslist" }"#)
    );
}
