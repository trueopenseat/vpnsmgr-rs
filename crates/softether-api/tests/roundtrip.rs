use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use softether_api::types::*;
use softether_api::{Bin, Dt};

fn fixture(name: &str) -> Value {
    let p = format!("{}/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn roundtrip<T: Serialize + DeserializeOwned>(name: &str) {
    let v = fixture(name);
    let t: T = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(&t).unwrap(),
        v,
        "{name} lost or changed data"
    );
}

#[test]
fn enum_hub_decodes() {
    let h: EnumHub = serde_json::from_value(fixture("EnumHub")).unwrap();
    assert_eq!(h.hub_list.len(), 3);
    assert_eq!(h.hub_list[0].hub_name, "hubname");
    assert_eq!(h.hub_list[0].hub_type, HubType::STANDALONE);
    assert_eq!(h.hub_list[0].ex_recv_broadcast_bytes, 0);
}

#[test]
fn fixtures_roundtrip_exactly() {
    roundtrip::<EnumHub>("EnumHub");
    roundtrip::<ServerInfo>("GetServerInfo");
    roundtrip::<ServerStatus>("GetServerStatus");
    roundtrip::<SetUser>("GetUser");
    roundtrip::<VhOption>("GetSecureNATOption");
    roundtrip::<EnumSession>("EnumSession");
    roundtrip::<Capslist>("GetCaps");
    roundtrip::<CreateLink>("GetLink");
    roundtrip::<CreateHub>("GetHub");
}

#[test]
fn unknown_enum_value_ok() {
    let i: EnumHubItem = serde_json::from_value(json!({"HubType_u32": 99})).unwrap();
    assert_eq!(i.hub_type, HubType(99));
    assert_eq!(i.hub_type.name(), None);
    assert_eq!(HubType::FARM_STATIC.name(), Some("FarmStatic"));
}

#[test]
fn extra_and_missing_fields_ok() {
    let i: EnumHubItem =
        serde_json::from_value(json!({"HubName_str": "x", "Future_u32": 1})).unwrap();
    assert_eq!(i.hub_name, "x");
    assert!(!i.online);
}

#[test]
fn dt_parses() {
    assert!(Dt("2024-08-01T12:24:36.123".into()).to_datetime().is_some());
    assert!(Dt("2024-08-01T12:24:36Z".into()).to_datetime().is_some());
    assert!(Dt("".into()).to_datetime().is_none());
}

#[test]
fn bin_base64() {
    let b: Bin = serde_json::from_value(json!("SGVsbG8gV29ybGQ=")).unwrap();
    assert_eq!(b.0, b"Hello World");
    assert_eq!(serde_json::to_value(&b).unwrap(), json!("SGVsbG8gV29ybGQ="));
    let empty: Bin = serde_json::from_value(json!(null)).unwrap();
    assert!(empty.0.is_empty());
}

#[test]
fn unknown_fields_survive_roundtrip() {
    let v = json!({"HubName_str": "x", "MemberPassword_bin": "AAEC", "Future_u32": 5});
    let i: EnumHubItem = serde_json::from_value(v).unwrap();
    let back = serde_json::to_value(&i).unwrap();
    assert_eq!(back["MemberPassword_bin"], "AAEC");
    assert_eq!(back["Future_u32"], 5);
    assert_eq!(back["HubName_str"], "x");
}
