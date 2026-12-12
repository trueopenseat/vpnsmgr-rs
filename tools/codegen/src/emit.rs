//! Renders the parsed model as Rust source.

use crate::parse::{Method, Model};
use std::fmt::Write;

fn doc_lines(out: &mut String, doc: &Option<String>, indent: &str) {
    if let Some(d) = doc {
        for line in d.lines() {
            let _ = writeln!(out, "{indent}/// {}", line.trim());
        }
    }
}

fn screaming(name: &str) -> String {
    crate::parse::snake_case(name).to_ascii_uppercase()
}

/// Emits `types.rs`.
pub fn emit_types(model: &Model) -> String {
    let mut o = String::new();
    o.push_str("use crate::values::{Bin, Dt};\nuse serde::{Deserialize, Serialize};\n\n");
    for e in &model.enums {
        doc_lines(&mut o, &e.doc, "");
        let _ = writeln!(
            o,
            "#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]\n#[serde(transparent)]\npub struct {}(pub u32);\n",
            e.rust_name
        );
        let _ = writeln!(o, "impl {} {{", e.rust_name);
        for v in &e.variants {
            doc_lines(&mut o, &v.doc, "    ");
            let _ = writeln!(
                o,
                "    pub const {}: Self = Self({});",
                screaming(&v.name),
                v.value
            );
        }
        o.push_str("\n    /// The upstream name of this value, if it is a known one.\n");
        o.push_str("    pub fn name(self) -> Option<&'static str> {\n        match self.0 {\n");
        let mut seen = std::collections::HashSet::new();
        for v in &e.variants {
            if seen.insert(v.value) {
                let _ = writeln!(o, "            {} => Some(\"{}\"),", v.value, v.name);
            }
        }
        o.push_str("            _ => None,\n        }\n    }\n}\n\n");
    }
    for c in &model.classes {
        doc_lines(&mut o, &c.doc, "");
        let _ = writeln!(
            o,
            "#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]\n#[serde(default)]\npub struct {} {{",
            c.rust_name
        );
        for f in &c.fields {
            doc_lines(&mut o, &f.doc, "    ");
            let _ = writeln!(
                o,
                "    #[serde(rename = \"{}\")]\n    pub {}: {},",
                f.json_name, f.rust_name, f.rust_type
            );
        }
        o.push_str(
            "    /// Fields this version does not know about, sent back unchanged.\n    #[serde(flatten, skip_serializing_if = \"serde_json::Map::is_empty\")]\n    pub extra: serde_json::Map<String, serde_json::Value>,\n",
        );
        o.push_str("}\n\n");
    }
    o
}

/// Emits `methods.rs`.
pub fn emit_methods(methods: &[Method]) -> String {
    let mut o = String::new();
    o.push_str("use super::types::*;\nuse crate::{ApiError, Client};\n\nimpl Client {\n");
    for m in methods {
        doc_lines(&mut o, &m.doc, "    ");
        match &m.param {
            Some(p) => {
                let _ = writeln!(
                    o,
                    "    pub async fn {}(&self, req: &{p}) -> Result<{}, ApiError> {{\n        self.call(\"{}\", req).await\n    }}\n",
                    m.rust_name, m.ret, m.method
                );
            }
            None => {
                let _ = writeln!(
                    o,
                    "    pub async fn {}(&self) -> Result<{}, ApiError> {{\n        self.call(\"{}\", &{}::default()).await\n    }}\n",
                    m.rust_name, m.ret, m.method, m.ret
                );
            }
        }
    }
    o.push_str("}\n");
    o
}

/// Emits `schema.rs`: field and method tables for runtime introspection.
pub fn emit_schema(model: &Model, methods: &[Method]) -> String {
    let mut o = String::from(
        "/// One JSON field of a type.\n#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct FieldSchema {\n    pub json: &'static str,\n    /// Rust type as written in `types.rs`, e.g. `u32`, `Vec<EnumHubItem>`.\n    pub ty: &'static str,\n}\n\n\
         /// A generated type and its JSON fields.\n#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct TypeSchema {\n    pub name: &'static str,\n    pub fields: &'static [FieldSchema],\n}\n\n\
         /// An RPC method with its parameter and result types.\n#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub struct MethodSchema {\n    pub name: &'static str,\n    pub param: Option<&'static str>,\n    pub result: &'static str,\n}\n\n",
    );
    o.push_str("pub const TYPES: &[TypeSchema] = &[\n");
    for c in &model.classes {
        let fields: Vec<String> = c
            .fields
            .iter()
            .map(|f| {
                format!(
                    "FieldSchema {{ json: \"{}\", ty: \"{}\" }}",
                    f.json_name, f.rust_type
                )
            })
            .collect();
        let _ = writeln!(
            o,
            "    TypeSchema {{ name: \"{}\", fields: &[{}] }},",
            c.rust_name,
            fields.join(", ")
        );
    }
    o.push_str("];\n\npub const METHODS: &[MethodSchema] = &[\n");
    for m in methods {
        let param = match &m.param {
            Some(p) => format!("Some(\"{p}\")"),
            None => "None".into(),
        };
        let _ = writeln!(
            o,
            "    MethodSchema {{ name: \"{}\", param: {param}, result: \"{}\" }},",
            m.method, m.ret
        );
    }
    o.push_str("];\n");
    o
}
