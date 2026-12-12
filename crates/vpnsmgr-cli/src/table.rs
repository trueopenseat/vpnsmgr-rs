//! Plain-text output: aligned tables and `label: value` lists.

/// Rows under headers, columns padded to their widest cell.
pub fn table(headers: &[&str], rows: &[Vec<String>]) -> String {
    let width = |i: usize| {
        rows.iter()
            .map(|r| r.get(i).map_or(0, |c| c.chars().count()))
            .chain([headers[i].chars().count()])
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..headers.len()).map(width).collect();
    let line = |cells: &mut dyn Iterator<Item = &str>| {
        let parts: Vec<String> = cells
            .zip(&widths)
            .map(|(c, w)| format!("{c:<w$}", w = *w))
            .collect();
        parts.join("  ").trim_end().to_string() + "\n"
    };
    let mut out = line(&mut headers.iter().copied());
    for r in rows {
        out += &line(&mut r.iter().map(String::as_str));
    }
    out
}

/// `label: value` lines with the values lined up.
pub fn pairs(items: &[(String, String)]) -> String {
    let w = items
        .iter()
        .map(|(l, _)| l.chars().count())
        .max()
        .unwrap_or(0);
    items
        .iter()
        .map(|(l, v)| format!("{l:<w$}  {v}\n", l = format!("{l}:"), w = w + 1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_line_up() {
        let t = table(
            &["Name", "Status"],
            &[
                vec!["VPN".into(), "Online".into()],
                vec!["Laboratory".into(), "Offline".into()],
            ],
        );
        assert_eq!(
            t,
            "Name        Status\nVPN         Online\nLaboratory  Offline\n"
        );
    }

    #[test]
    fn pairs_line_up() {
        assert_eq!(
            pairs(&[
                ("Port".into(), "443".into()),
                ("Host name".into(), "a".into())
            ]),
            "Port:       443\nHost name:  a\n"
        );
    }
}
