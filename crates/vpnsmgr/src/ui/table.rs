//! A table of JSON rows with `spec::Column`s.

use crate::spec::Column;
use gpui_kit::component::h_flex;
use gpui_kit::component::table::{Column as TableColumn, TableDelegate, TableState};
use gpui_kit::*;
use serde_json::Value;

pub struct Rows {
    pub columns: Vec<Column>,
    pub rows: Vec<Value>,
    /// The icon before each row's first cell, when pictures are on.
    pub icon: Option<crate::art::RowIcon>,
}

impl TableDelegate for Rows {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }
    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }
    fn column(&self, ix: usize, _: &App) -> TableColumn {
        let c = &self.columns[ix];
        TableColumn::new(format!("c{ix}"), c.header).width(px(c.width))
    }
    fn render_td(
        &mut self,
        row: usize,
        col: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let icon = match (col, self.icon, self.rows.get(row)) {
            (0, Some(f), Some(r)) => super::art::icon(f(r), 16.),
            _ => None,
        };
        h_flex()
            .gap_1p5()
            .min_w_0()
            .children(icon)
            .child(div().truncate().child(self.text(row, col)))
    }
    fn cell_label(&self, row: usize, col: usize, _: &App) -> Option<SharedString> {
        Some(self.text(row, col).into())
    }
}

impl Rows {
    pub fn text(&self, row: usize, col: usize) -> String {
        match (self.rows.get(row), self.columns.get(col)) {
            (Some(r), Some(c)) => (c.cell)(r),
            _ => String::new(),
        }
    }
}
