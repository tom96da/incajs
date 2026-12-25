// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The sink of the warning lines, the record of the lines each node has printed, and the
//! operations of the document that report through them.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use inca_node::{NodeId, VirtualNode, VirtualTree};

use crate::DocumentState;

/// Receives the warning lines. A node prints each style line once. The sink writes to stderr by
/// default.
pub(crate) struct StyleWarnings {
    sink: Rc<dyn Fn(&str)>,
    /// The lines printed for each node, as the text without the node suffix.
    printed: HashMap<NodeId, HashSet<String>>,
}

impl Default for StyleWarnings {
    fn default() -> Self {
        Self {
            sink: Rc::new(|line| eprintln!("{line}")),
            printed: HashMap::new(),
        }
    }
}

impl StyleWarnings {
    /// Replaces the sink that receives the lines.
    pub(crate) fn set_sink(&mut self, sink: Rc<dyn Fn(&str)>) {
        self.sink = sink;
    }

    /// Prints `line` and records nothing.
    pub(crate) fn report_line(&self, line: &str) {
        (self.sink)(&one_line(line));
    }

    /// Prints the `warning` of a style of `node_id` as `<warning> on node <id> (<tag>)`, once for
    /// each node and line.
    pub(crate) fn report(&mut self, tree: &VirtualTree, node_id: NodeId, warning: &str) {
        if self
            .printed
            .entry(node_id)
            .or_default()
            .insert(warning.to_owned())
        {
            let tag = tree.get(node_id).map_or("", VirtualNode::local_name);
            (self.sink)(&one_line(&format!("{warning} on node {node_id} ({tag})")));
        }
    }

    /// Drops the lines recorded for a freed node.
    pub(crate) fn forget(&mut self, node_id: NodeId) {
        self.printed.remove(&node_id);
    }

    /// Whether no node has a recorded line.
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.printed.is_empty()
    }
}

/// `line` with each control character written as an escape, so that the text of a document never
/// ends or reshapes a line.
fn one_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

impl DocumentState {
    /// Replaces the sink that receives the warning lines. The default sink writes to stderr.
    pub fn set_warning_sink(&mut self, sink: Rc<dyn Fn(&str)>) {
        self.warnings.set_sink(sink);
    }

    /// Sends the sink a line for each warning of the `<style>` sheets parsed since the last call.
    pub fn report_sheet_warnings(&mut self) {
        for warning in self.style.take_style_warnings(&self.tree) {
            self.warnings.report_line(&warning);
        }
    }

    /// Sets a sink that keeps each warning line in the returned list.
    // State of one test.
    #[allow(clippy::disallowed_types)]
    #[cfg(any(test, feature = "test-support"))]
    pub fn record_warnings(&mut self) -> Rc<std::cell::RefCell<Vec<String>>> {
        let lines = Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = Rc::clone(&lines);
        self.set_warning_sink(Rc::new(move |line| sink.borrow_mut().push(line.to_owned())));
        lines
    }

    /// Reports a style warning of `node_id` through the sink, once for each node and line.
    pub(crate) fn warn_style(&mut self, node_id: NodeId, line: &str) {
        self.warnings.report(&self.tree, node_id, line);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::tests::{BODY, mounted};

    /// A `StyleWarnings` that sends each line to a list the caller reads.
    // State of one test.
    #[allow(clippy::disallowed_types)]
    fn collecting() -> (StyleWarnings, Rc<std::cell::RefCell<Vec<String>>>) {
        let lines = Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = Rc::clone(&lines);
        let mut warnings = StyleWarnings::default();
        warnings.set_sink(Rc::new(move |line| sink.borrow_mut().push(line.to_owned())));
        (warnings, lines)
    }

    #[test]
    fn a_line_prints_once_for_each_node() {
        let mut tree = VirtualTree::new();
        let a = tree.create_node("div").unwrap();
        let b = tree.create_node("p").unwrap();
        let (mut warnings, lines) = collecting();

        warnings.report(&tree, a, "x");
        warnings.report(&tree, a, "x");
        warnings.report(&tree, b, "x");

        assert_eq!(
            *lines.borrow(),
            [format!("x on node {a} (div)"), format!("x on node {b} (p)")]
        );
    }

    #[test]
    fn a_forgotten_node_prints_its_line_again() {
        let mut tree = VirtualTree::new();
        let a = tree.create_node("div").unwrap();
        let (mut warnings, lines) = collecting();
        warnings.report(&tree, a, "x");

        warnings.forget(a);
        assert!(warnings.is_empty());
        warnings.report(&tree, a, "x");

        assert_eq!(lines.borrow().len(), 2);
    }

    #[test]
    fn a_reported_line_prints_as_it_is() {
        let (warnings, lines) = collecting();

        warnings.report_line("y");

        assert_eq!(*lines.borrow(), ["y"]);
    }

    #[test]
    fn a_reported_line_with_control_characters_reaches_the_sink_as_one_line() {
        let (warnings, lines) = collecting();

        warnings.report_line("a\nb\u{1b}[0m \u{5d0}");

        assert_eq!(*lines.borrow(), ["a\\nb\\u{1b}[0m \u{5d0}"]);
    }

    #[test]
    fn a_node_line_with_control_characters_reaches_the_sink_as_one_line() {
        let mut tree = VirtualTree::new();
        let a = tree.create_node("div").unwrap();
        let (mut warnings, lines) = collecting();

        warnings.report(&tree, a, "c\rd");

        assert_eq!(*lines.borrow(), [format!("c\\rd on node {a} (div)")]);
    }

    #[test]
    fn the_sheet_warnings_since_the_last_report_reach_the_sink() {
        let (mut document, view, _) = mounted();
        let lines = document.record_warnings();
        let style = document.create_node("style").unwrap();
        let text = document.create_node("#text").unwrap();
        document.set_data(text, ".a { bogus: 1 }").unwrap();
        document.append_child(&view, style, text).unwrap();
        document.append_child(&view, BODY, style).unwrap();

        document.report_sheet_warnings();

        assert_eq!(
            *lines.borrow(),
            ["ignoring unknown style key `bogus` in <style>"]
        );
    }

    #[test]
    fn a_freed_node_drops_the_style_lines_it_reported() {
        let (mut document, mut view, node) = mounted();
        document.set_style_prop(node, "bogus", "1").unwrap();
        let reported = !document.warnings.is_empty();

        let _released = document.destroy_node(&mut view, node);

        assert_eq!((reported, document.warnings.is_empty()), (true, true));
    }
}
