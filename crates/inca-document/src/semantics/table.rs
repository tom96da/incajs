// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! HTML's table model: the slots of a table and the cells a `th` heads.

use inca_node::tree::{NodeId, VirtualNode, VirtualTree, parse_integer_saturating};

/// What a `th` heads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Header {
    /// A column header or a column group header.
    Column,
    /// A row header or a row group header.
    Row,
}

/// What `th` heads, by its `scope` state, else by the cells of its table in the Auto state. `None`
/// for a `th` that heads nothing or sits in no table.
pub(super) fn header_kind(tree: &VirtualTree, th: NodeId) -> Option<Header> {
    let scope = tree
        .get(th)?
        .attributes()
        .get("scope")
        .map(|value| value.text().to_ascii_lowercase());
    match scope.as_deref() {
        Some("col" | "colgroup") => return Some(Header::Column),
        Some("row" | "rowgroup") => return Some(Header::Row),
        _ => {}
    }
    let table = tree
        .ancestors(th)
        .skip(1)
        .find(|&id| tree.get(id).is_some_and(|node| node.is_html("table")))?;
    let cells = table_slots(tree, table).cells;
    let header = cells.iter().find(|cell| cell.node == th)?;
    let data = cells.iter().filter(|cell| cell.data);
    if !data.clone().any(|cell| header.shares_rows(cell)) {
        Some(Header::Column)
    } else if !data.clone().any(|cell| header.shares_columns(cell)) {
        Some(Header::Row)
    } else {
        None
    }
}

/// A cell of a table and the slots it covers.
struct Cell {
    node: NodeId,
    /// Whether the cell is a `td`.
    data: bool,
    x: usize,
    y: usize,
    width: usize,
    height: usize,
}

impl Cell {
    fn covers(&self, x: usize, y: usize) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }

    fn shares_rows(&self, other: &Cell) -> bool {
        self.y < other.y + other.height && other.y < self.y + self.height
    }

    fn shares_columns(&self, other: &Cell) -> bool {
        self.x < other.x + other.width && other.x < self.x + self.width
    }
}

/// The state of HTML's "forming a table", with each slot covered by the cells whose rectangles
/// hold it.
#[derive(Default)]
struct Slots {
    cells: Vec<Cell>,
    width: usize,
    height: usize,
    current: usize,
    /// The cells with `rowspan="0"` that grow to the end of their row group.
    growing: Vec<usize>,
    /// The cells of the earlier rows that reach the current row.
    open: Vec<usize>,
}

/// The slots of `table`, from its `tr` children and the rows of its `thead`, `tbody` and `tfoot`,
/// in tree order.
fn table_slots(tree: &VirtualTree, table: NodeId) -> Slots {
    let mut slots = Slots::default();
    for child in html_children(tree, table) {
        match child.local_name() {
            "tr" => slots.row(tree, child),
            "thead" | "tbody" | "tfoot" => {
                slots.end_group();
                for row in html_children(tree, child.id()).filter(|row| row.is_html("tr")) {
                    slots.row(tree, row);
                }
                slots.end_group();
            }
            _ => {}
        }
    }
    slots.end_group();
    slots
}

fn html_children(tree: &VirtualTree, id: NodeId) -> impl Iterator<Item = &VirtualNode> {
    tree.get(id)
        .into_iter()
        .flat_map(|node| node.children().iter().filter_map(|&child| tree.get(child)))
        .filter(|node| node.in_html_namespace())
}

/// The value of `name` on `element` by the rules for parsing non-negative integers.
fn non_negative(element: &VirtualNode, name: &str) -> Option<usize> {
    let value = parse_integer_saturating(&element.attributes().get(name)?.text())?;
    usize::try_from(value).ok()
}

impl Slots {
    /// HTML's algorithm for processing rows.
    fn row(&mut self, tree: &VirtualTree, tr: &VirtualNode) {
        if self.height == self.current {
            self.height += 1;
        }
        self.grow(self.current);
        let (cells, current) = (&self.cells, self.current);
        self.open
            .retain(|&cell| cells[cell].y + cells[cell].height > current);
        let first = self.cells.len();
        let mut x = 0;
        for cell in
            html_children(tree, tr.id()).filter(|cell| cell.is_html("td") || cell.is_html("th"))
        {
            while x < self.width
                // A cell of this row lies before `x`, so only the open cells can cover the slot.
                && let Some(covering) = self
                    .open
                    .iter()
                    .map(|&cell| &self.cells[cell])
                    .find(|covering| covering.covers(x, self.current))
            {
                x = covering.x + covering.width;
            }
            if x == self.width {
                self.width += 1;
            }
            let width = non_negative(cell, "colspan")
                .filter(|&span| span > 0)
                .map_or(1, |span| span.min(1000));
            let rowspan = non_negative(cell, "rowspan");
            let height = rowspan
                .filter(|&span| span > 0)
                .map_or(1, |span| span.min(65534));
            self.width = self.width.max(x + width);
            self.height = self.height.max(self.current + height);
            if rowspan == Some(0) {
                self.growing.push(self.cells.len());
            }
            self.cells.push(Cell {
                node: cell.id(),
                data: cell.is_html("td"),
                x,
                y: self.current,
                width,
                height,
            });
            x += width;
        }
        self.open.extend(first..self.cells.len());
        self.current += 1;
    }

    /// HTML's algorithm for growing downward-growing cells, through the row `last`.
    fn grow(&mut self, last: usize) {
        for &index in &self.growing {
            let cell = &mut self.cells[index];
            cell.height = last + 1 - cell.y;
        }
    }

    /// HTML's algorithm for ending a row group, which grows the downward-growing cells through
    /// the last row at once.
    fn end_group(&mut self) {
        if self.current < self.height {
            self.grow(self.height - 1);
            self.current = self.height;
        }
        self.growing.clear();
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::DocumentState;
    use crate::tests::{RecordingView, page};
    use inca_node::tree::NodeId;
    use rstest::rstest;

    const HTML: &str = "http://www.w3.org/1999/xhtml";

    fn role_of(document: &DocumentState, id: NodeId) -> &'static str {
        document.role(id).unwrap().as_str()
    }

    #[rstest]
    #[case::col("col", "columnheader")]
    #[case::colgroup("colgroup", "columnheader")]
    #[case::row("row", "rowheader")]
    #[case::rowgroup("rowgroup", "rowheader")]
    #[case::upper_case("COL", "columnheader")]
    fn a_th_heads_what_its_scope_says(#[case] scope: &str, #[case] want: &str) {
        let (document, ids) = page(&format!(
            r#"<table><tr><th id="t" scope="{scope}">h</th><td>d</td></tr><tr><td>d</td><td>d</td></tr></table>"#
        ));

        assert_eq!(role_of(&document, ids["t"]), want);
    }

    #[rstest]
    #[case::in_thead(
        r#"<table><thead><tr><th id="t">h</th></tr></thead><tbody><tr><td>d</td></tr></tbody></table>"#,
        "columnheader"
    )]
    #[case::in_a_row_of_th(
        r#"<table><tr><th id="t">a</th><th>b</th></tr><tr><td>1</td><td>2</td></tr></table>"#,
        "columnheader"
    )]
    #[case::first_beside_a_td(
        r#"<table><tr><th id="t">h</th><td>d</td></tr></table>"#,
        "rowheader"
    )]
    #[case::after_a_td(r#"<table><tr><td>d</td><th id="t">h</th></tr></table>"#, "rowheader")]
    #[case::bogus_scope(
        r#"<table><tr><th id="t" scope="bogus">h</th><td>d</td></tr></table>"#,
        "rowheader"
    )]
    #[case::heads_nothing(
        r#"<table><tr><th id="t">h</th><td>d</td></tr><tr><td>d</td><td>d</td></tr></table>"#,
        "cell"
    )]
    #[case::heads_nothing_in_a_grid(
        r#"<table role="grid"><tr><th id="t">h</th><td>d</td></tr><tr><td>d</td><td>d</td></tr></table>"#,
        "gridcell"
    )]
    #[case::row_of_th_in_a_grid(
        r#"<table role="grid"><tr><th id="t">a</th><th>b</th></tr><tr><td>1</td><td>2</td></tr></table>"#,
        "columnheader"
    )]
    #[case::rowspan(
        r#"<table><tr><th id="t" rowspan="2">h</th><td>a</td></tr><tr><td>b</td></tr></table>"#,
        "rowheader"
    )]
    #[case::colspan(
        r#"<table><tr><th id="t" colspan="2">h</th><td>a</td></tr><tr><td>b</td><td>c</td></tr></table>"#,
        "cell"
    )]
    #[case::rowspan_past_i32(
        r#"<table><tr><th id="t" rowspan="2147483648">h</th><td>a</td></tr><tr><td>b</td></tr></table>"#,
        "rowheader"
    )]
    #[case::colspan_past_i32(
        r#"<table><tr><th id="t" colspan="2147483648">h</th><td>a</td></tr><tr><th>g</th><td>b</td></tr></table>"#,
        "cell"
    )]
    #[case::rowspan_zero(
        r#"<table><tbody><tr><th id="t" rowspan="0">h</th><td>a</td></tr><tr><td>b</td></tr></tbody></table>"#,
        "rowheader"
    )]
    fn a_th_in_the_auto_state_heads_what_the_cells_of_its_table_give(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        let (document, ids) = page(markup);

        assert_eq!(role_of(&document, ids["t"]), want);
    }

    /// A `table` whose children are a `tr` for each of `rows`, holding its cells, and then a
    /// `tbody` with a row of `tbody_row` when given. Returns the document and the `th` whose `id`
    /// is `t`.
    fn tr_children(rows: &[&str], tbody_row: Option<&str>) -> (DocumentState, NodeId) {
        let (mut document, ids) = page(r#"<table id="table"></table>"#);
        let view = RecordingView::default();
        let append = |document: &mut DocumentState, parent: NodeId, tag: &str| {
            let child = document.create_element_ns(Some(HTML), None, tag).unwrap();
            document.append_child(&view, parent, child).unwrap();
            child
        };
        let fill = |document: &mut DocumentState, tr: NodeId, cells: &str| {
            let (container, parsed) = document.parse_inner(tr, cells).unwrap();
            document
                .replace_children(&RecordingView::default(), container, &parsed)
                .unwrap();
        };
        for cells in rows {
            let tr = append(&mut document, ids["table"], "tr");
            fill(&mut document, tr, cells);
        }
        if let Some(cells) = tbody_row {
            let tbody = append(&mut document, ids["table"], "tbody");
            let tr = append(&mut document, tbody, "tr");
            fill(&mut document, tr, cells);
        }
        let tree = document.tree();
        let th = tree
            .subtree(ids["table"])
            .into_iter()
            .find(|&id| tree.get(id).unwrap().attributes().contains_key("id") && id != ids["table"])
            .unwrap();
        (document, th)
    }

    #[test]
    fn the_tr_children_of_a_table_are_its_rows() {
        let (document, th) = tr_children(
            &[r#"<th id="t">h</th><td>a</td>"#, "<td>b</td><td>c</td>"],
            None,
        );

        assert_eq!(role_of(&document, th), "cell");
    }

    #[test]
    fn the_tr_children_of_a_table_form_one_row_group() {
        let (document, th) = tr_children(
            &[r#"<th id="t" rowspan="0">h</th><td>a</td>"#, "<td>b</td>"],
            None,
        );

        assert_eq!(role_of(&document, th), "rowheader");
    }

    #[test]
    fn a_tbody_ends_the_row_group_of_the_tr_children() {
        let (document, th) = tr_children(
            &[r#"<th id="t" rowspan="0">h</th><td>a</td>"#, "<td>b</td>"],
            Some("<td>c</td>"),
        );

        assert_eq!(role_of(&document, th), "cell");
    }

    #[test]
    fn a_one_cell_table_is_a_table() {
        let (document, ids) = page(r#"<table id="t"><tr><td>x</td></tr></table>"#);

        assert_eq!(role_of(&document, ids["t"]), "table");
    }
}
