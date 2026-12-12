//! RPCs the server's JSON-RPC API accepts that the upstream C# client, which
//! the generated schema is read from, does not declare. Field names follow
//! `OutRpcEnumEthVLan`, `OutRpcEnumLicenseKey`, `OutRpcLicenseStatus` and
//! `InRpcTest` in Cedar/Admin.c.

use crate::schema::{FieldSchema, MethodSchema, TypeSchema};

const fn f(json: &'static str, ty: &'static str) -> FieldSchema {
    FieldSchema { json, ty }
}

pub static TYPES: &[TypeSchema] = &[
    TypeSchema {
        name: "EnumEthVLan",
        fields: &[f("Devices", "Vec<EnumEthVLanItem>")],
    },
    TypeSchema {
        name: "EnumEthVLanItem",
        fields: &[
            f("DeviceName_str", "String"),
            f("Guid_str", "String"),
            f("DeviceInstanceId_str", "String"),
            f("DriverName_str", "String"),
            f("DriverType_str", "String"),
            f("Support_bool", "bool"),
            f("Enabled_bool", "bool"),
        ],
    },
    TypeSchema {
        name: "EnumLicenseKey",
        fields: &[
            f("NumItem_u32", "u32"),
            f("LicenseKeyList", "Vec<EnumLicenseKeyItem>"),
        ],
    },
    TypeSchema {
        name: "EnumLicenseKeyItem",
        fields: &[
            f("Id_u32", "u32"),
            f("LicenseKey_str", "String"),
            f("LicenseId_str", "String"),
            f("LicenseName_str", "String"),
            f("Expires_dt", "Dt"),
            f("Status_u32", "u32"),
            f("ProductId_u32", "u32"),
            f("SystemId_u64", "u64"),
            f("SerialId_u32", "u32"),
        ],
    },
    TypeSchema {
        name: "LicenseStatus",
        fields: &[
            f("EditionId_u32", "u32"),
            f("EditionStr_str", "String"),
            f("SystemId_u64", "u64"),
            f("SystemExpires_dt", "Dt"),
            f("NumClientConnectLicense_u32", "u32"),
            f("NumBridgeConnectLicense_u32", "u32"),
            f("NeedSubscription_bool", "bool"),
            f("AllowEnterpriseFunction_bool", "bool"),
            f("SubscriptionExpires_dt", "Dt"),
            f("IsSubscriptionExpired_bool", "bool"),
            f("NumUserCreationLicense_u32", "u32"),
            f("ReleaseDate_dt", "Dt"),
        ],
    },
];

pub static METHODS: &[MethodSchema] = &[
    // Windows servers only; others answer "not supported".
    MethodSchema {
        name: "EnumEthVLan",
        param: None,
        result: "EnumEthVLan",
    },
    // StrValue_str = device name, IntValue_u32 = 1 to enable, 0 to disable.
    MethodSchema {
        name: "SetEnableEthVLan",
        param: Some("Test"),
        result: "Test",
    },
    // Licenses: servers that report `b_support_license` (commercial
    // editions); the open-source server answers "not supported".
    MethodSchema {
        name: "GetLicenseStatus",
        param: None,
        result: "LicenseStatus",
    },
    MethodSchema {
        name: "EnumLicenseKey",
        param: None,
        result: "EnumLicenseKey",
    },
    // StrValue_str = license key.
    MethodSchema {
        name: "AddLicenseKey",
        param: Some("Test"),
        result: "Test",
    },
    // IntValue_u32 = the key's Id.
    MethodSchema {
        name: "DelLicenseKey",
        param: Some("Test"),
        result: "Test",
    },
    // Undocumented server-administrator call the official manager uses for
    // per-server flags: IntValue_u32 = 8 reads and 9 sets (StrValue_str "1")
    // "the IPsec question was shown".
    MethodSchema {
        name: "Debug",
        param: Some("Test"),
        result: "Test",
    },
];

/// Every known RPC method: the generated ones, then these.
pub fn all_methods() -> impl Iterator<Item = &'static MethodSchema> {
    crate::schema::METHODS.iter().chain(METHODS)
}
