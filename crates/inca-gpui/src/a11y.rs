// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The platform accessibility tree: a platform node for each node of the accessibility tree.

mod actions;
mod children;
mod properties;
mod role;
mod runs;
mod select;

use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, Div, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels,
    Stateful, Window, accesskit,
};
use inca_document::{
    AccessibilityTree, AccessibleAction, AccessibleActions, Content, DocumentState, Role, Words,
};
use inca_node::NodeId;
use inca_node::form::shown_label;
use inca_style::spec::ElementSpec;

pub use actions::A11yRequest;
pub(crate) use children::Links;
pub use children::PlatformIds;

use actions::{platform_action, request_of};
use children::{arrange, platform_children, pushed_children};
use properties::write_properties;
use role::node_role;
use runs::{RunMap, text_runs};
use select::{OptionClick, SelectPlatform, read_options};

pub use select::SelectRead;

use crate::event_sink::EventSink;

/// What the platform node of each element reads from the document beside the accessibility tree.
pub type NodeReads = HashMap<NodeId, (Words, AccessibleActions, Option<SelectRead>)>;

/// The [`NodeReads`] of the elements of `spec` and its subtree that `tree` holds, and of the
/// options and groups of each `select` among them.
#[must_use]
pub fn node_reads(
    document: &DocumentState,
    tree: &AccessibilityTree,
    spec: &ElementSpec,
) -> NodeReads {
    let mut reads = NodeReads::new();
    let mut pending = vec![spec];
    while let Some(spec) = pending.pop() {
        let id = spec.id;
        if let Some(Content::Element(data)) = tree.node(id).map(|entry| &entry.content) {
            let words = document.text_control_words(id);
            let dom = document.tree();
            let select = dom.get(id).is_some_and(|node| node.is_html("select"));
            let select = select.then(|| {
                read_options(document, tree, id, &mut reads);
                SelectRead {
                    value: (data.role == Some(Role::Combobox)).then(|| shown_label(dom, id)),
                    highlighted: dom
                        .popup()
                        .filter(|popup| popup.select == id)
                        .and_then(|popup| popup.highlighted),
                }
            });
            reads.insert(id, (words, document.accessible_actions(id), select));
        }
        pending.extend(&spec.children);
    }
    reads
}

/// What the builder needs while assistive technology is active.
// Shared between `gpui` closures. No borrow spans a call into the event sink.
#[allow(clippy::disallowed_types)]
pub struct A11yFrame<'a> {
    /// The accessibility tree of the document that is drawn.
    pub tree: &'a AccessibilityTree,
    /// What [`node_reads`] read from that document.
    pub reads: &'a NodeReads,
    /// The scale factor of the window.
    pub scale: f32,
    /// The ids that the window keeps between frames.
    pub ids: Rc<std::cell::RefCell<PlatformIds>>,
}

/// The runs that the frame drew of a text control, and their ids.
// Shared between `gpui` closures. No borrow spans a call into the event sink.
#[allow(clippy::disallowed_types)]
type DrawnRuns = Rc<std::cell::RefCell<(RunMap, Vec<accesskit::NodeId>)>>;

/// Gives `element` its platform node: its role, the listeners of the actions, and once its subtree
/// is prepainted, its properties, its children and the runs of its text.
// Shared between `gpui` closures. No borrow spans a call into the event sink.
#[allow(clippy::disallowed_types)]
pub(crate) fn expose<E: EventSink + Clone + 'static>(
    mut element: Stateful<Div>,
    spec: &ElementSpec,
    frame: &A11yFrame,
    links: &Rc<std::cell::RefCell<Links>>,
    dispatch: &E,
) -> Stateful<Div> {
    let id = spec.id;
    let Some(Content::Element(data)) = frame.tree.node(id).map(|entry| &entry.content) else {
        return element;
    };
    let Some(role) = node_role(frame.tree, id, data) else {
        return element;
    };
    let Some(&(words, actions, ref select)) = frame.reads.get(&id) else {
        return element;
    };
    let select = select
        .clone()
        .map(|read| SelectPlatform::new(read, frame, id));
    let popup = data.role == Some(Role::Combobox);
    let runs = DrawnRuns::default();
    element = element.role(role);
    for action in AccessibleAction::ALL.map(platform_action) {
        let (runs, sink) = (Rc::clone(&runs), dispatch.clone());
        element = element.on_a11y_action(action, move |data, window, cx| {
            let request = {
                let (map, run_ids) = &*runs.borrow();
                request_of(action, data, map, run_ids)
            };
            if let Some(request) = request {
                sink.a11y_action(id, request, window, cx);
            }
        });
    }
    let data = data.clone();
    let pushed = pushed_children(spec, frame.tree);
    let expected = platform_children(frame.tree, id);
    // `gpui` honors its own claim only below the focused node, so the property is written here.
    let focused = frame.tree.focus() == Some(id);
    let live = frame.tree.live_override(id);
    let (links, ids) = (Rc::clone(links), Rc::clone(&frame.ids));
    let (sink, scale) = (dispatch.clone(), frame.scale);
    element.a11y_synthetic_children(move |builder| {
        let node = builder.parent_node();
        write_properties(node, &data, actions, live);
        let listed = node.children().to_vec();
        node.set_children(arrange(
            &listed,
            id,
            &pushed,
            &expected,
            &mut links.borrow_mut(),
            &ids.borrow(),
        ));
        if focused && let Some(target) = links.borrow_mut().claim_active(&ids.borrow()) {
            node.set_active_descendant(target);
        }
        if let Some(select) = select {
            let announces = data.live_text.is_some();
            let built = select.push(builder, popup, announces, focused, &links.borrow().order);
            for (node_id, option) in built {
                let sink = sink.clone();
                let click = OptionClick(Box::new(move |window, cx| {
                    sink.a11y_action(option, A11yRequest::Click, window, cx);
                }));
                links.borrow_mut().clicks.push((node_id, click));
            }
        }
        let (Some(field), Some(state)) = (&data.text_field, sink.text_control(id)) else {
            return;
        };
        let layout = sink.text_control_layout(id);
        let mut text = text_runs(&state, field, words, &layout, scale);
        let run_ids: Vec<_> = (0..text.nodes.len())
            .map(|row| builder.synthetic_node_id(row))
            .collect();
        text.link(&run_ids);
        for (&run_id, node) in run_ids.iter().zip(text.nodes) {
            builder.push_child(run_id, node);
        }
        if let Some((anchor, caret)) = text.selection {
            let position = |(run, character_index): (usize, usize)| accesskit::TextPosition {
                node: run_ids[run],
                character_index,
            };
            builder
                .parent_node()
                .set_text_selection(accesskit::TextSelection {
                    anchor: position(anchor),
                    focus: position(caret),
                });
        }
        *runs.borrow_mut() = (text.map, run_ids);
    })
}

/// The root while assistive technology is active. It draws the root and, once every closure of the
/// frame has run, keeps the ids of the moved nodes.
// Shared between `gpui` closures. No borrow spans a call into the event sink.
#[allow(clippy::disallowed_types)]
pub(crate) struct FrameEnd {
    pub(crate) child: AnyElement,
    pub(crate) links: Rc<std::cell::RefCell<Links>>,
    pub(crate) ids: Rc<std::cell::RefCell<PlatformIds>>,
}

impl Element for FrameEnd {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.prepaint(window, cx);
        let clicks = std::mem::take(&mut self.links.borrow_mut().clicks);
        for (node_id, OptionClick(mut click)) in clicks {
            window.on_a11y_action(node_id, accesskit::Action::Click, move |_, window, cx| {
                click(window, cx);
            });
        }
        if self.links.borrow().finish(&mut self.ids.borrow_mut()) {
            // `refresh` does nothing while the window draws.
            window.on_next_frame(|window, _| window.refresh());
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// A text whose changes are not announced. It inherits the politeness of the nodes above, and
/// `gpui::Text` has no way to say otherwise.
pub(crate) struct SilentText(pub(crate) gpui::Text);

impl Element for SilentText {
    type RequestLayoutState = <gpui::Text as Element>::RequestLayoutState;
    type PrepaintState = <gpui::Text as Element>::PrepaintState;

    fn id(&self) -> Option<ElementId> {
        Element::id(&self.0)
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        self.0.a11y_role()
    }

    fn write_a11y_info(&self, node: &mut accesskit::Node) {
        self.0.write_a11y_info(node);
        node.set_live(accesskit::Live::Off);
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.0.request_layout(id, inspector_id, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        self.0
            .prepaint(id, inspector_id, bounds, request_layout, window, cx);
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.paint(
            id,
            inspector_id,
            bounds,
            request_layout,
            prepaint,
            window,
            cx,
        );
    }
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used)]

    use inca_document::platform::force_macos;
    use std::collections::HashMap;
    use std::rc::Rc;

    use gpui::{
        AnyElement, Div, ElementId, IntoElement as _, SharedString, Stateful, TestAppContext,
        Window, accesskit,
    };
    use inca_document::{
        AccessibilityTree, DocumentState, ElementData, Properties, Role, States, new_document_tree,
    };
    use inca_node::tree::{NodeId, VirtualTree};
    use inca_style::set_style;
    use inca_style::spec::{ElementSpec, build_spec};
    use inca_test_macros::gpui_cases;

    use super::{A11yFrame, FrameEnd, Links, PlatformIds, SilentText, arrange, node_reads};
    use crate::tests::{Probe, frame, mounted, probe};
    use crate::{Scrollbars, build_element};

    fn built(page: &Page, spec: &ElementSpec, probe: &Probe, active: bool) -> AnyElement {
        let reads = node_reads(&page.document, &page.tree, spec);
        let frame = A11yFrame {
            tree: &page.tree,
            reads: &reads,
            scale: 1.0,
            ids: Rc::default(),
        };
        let frame = active.then_some(&frame);
        build_element(spec, probe, Scrollbars::Overlay, frame)
    }

    /// The container that `build_element` gave `name` while assistive technology is active.
    fn exposed(
        page: &Page,
        name: &str,
        tracks: bool,
    ) -> (Option<ElementId>, Option<accesskit::Role>) {
        let probe = Probe { tracks, ..probe() };
        let mut element = built(page, page.spec_of(name), &probe, true);
        let root = element.downcast_mut::<FrameEnd>().unwrap();
        let container = root.child.downcast_mut::<Stateful<Div>>().unwrap();
        (Element_::id(container), Element_::a11y_role(container))
    }

    use gpui::Element as Element_;

    #[gpui::test]
    fn an_inert_container_has_no_id_while_nothing_reads_the_tree(_: &mut TestAppContext) {
        let page = page(&[Element("a", vec![("inert", "")], vec![])]);

        let mut element = built(&page, page.spec_of("a"), &probe(), false);

        assert!(element.downcast_mut::<Div>().is_some());
    }

    #[gpui::test]
    fn a_text_is_a_plain_string_while_nothing_reads_the_tree(_: &mut TestAppContext) {
        let page = page(&[Element("a", vec![], vec![Element("#text", vec![], vec![])])]);

        let mut element = built(&page, &page.spec_of("a").children[0], &probe(), false);

        assert!(element.downcast_mut::<SharedString>().is_some());
    }

    #[gpui::test]
    fn a_text_of_the_tree_is_a_text_element_with_its_id(_: &mut TestAppContext) {
        let page = page(&[Element("a", vec![], vec![Element("#text", vec![], vec![])])]);
        let spec = &page.spec_of("a").children[0];

        let mut element = built(&page, spec, &probe(), true);
        let root = element.downcast_mut::<FrameEnd>().unwrap();
        let text = root.child.downcast_mut::<gpui::Text>().unwrap();

        assert_eq!(
            Element_::id(text),
            Some(ElementId::Integer(u64::from(spec.id)))
        );
    }

    #[gpui::test]
    fn a_silenced_text_writes_that_it_is_off(_: &mut TestAppContext) {
        let text = vec![Element("#text", vec![], vec![])];
        let mut page = page(&[Element("a", vec![("role", "status")], text)]);
        let _macos = force_macos(true);
        page.tree = page.document.frame_accessibility_tree();
        let spec = &page.spec_of("a").children[0];
        let mut node = accesskit::Node::new(accesskit::Role::Label);

        let mut element = built(&page, spec, &probe(), true);
        let root = element.downcast_mut::<FrameEnd>().unwrap();
        let text = root.child.downcast_mut::<SilentText>().unwrap();
        Element_::write_a11y_info(text, &mut node);

        assert_eq!(
            (node.value(), node.live()),
            (Some("x"), Some(accesskit::Live::Off))
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::untracked(false)]
    #[case::tracked(true)]
    fn a_container_keeps_the_id_of_its_node_when_tracking_starts(
        _: &mut TestAppContext,
        tracks: bool,
    ) {
        let page = page(&[Element("a", vec![("inert", "")], vec![])]);

        let (id, _) = exposed(&page, "a", tracks);

        assert_eq!(id, Some(ElementId::Integer(u64::from(page.id("a")))));
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::button(vec![("role", "button")], Some(accesskit::Role::Button))]
    #[case::excluded(vec![("role", "button"), ("aria-hidden", "true")], None)]
    #[case::no_role(vec![], None)]
    fn a_node_takes_a_role_only_when_it_gets_a_platform_node(
        _: &mut TestAppContext,
        attributes: Vec<(&'static str, &'static str)>,
        want: Option<accesskit::Role>,
    ) {
        let page = page(&[Element("a", attributes, vec![])]);

        assert_eq!(exposed(&page, "a", false).1, want);
    }

    #[gpui::test]
    fn the_document_element_takes_the_document_role(_: &mut TestAppContext) {
        let page = page(&[]);
        let probe = probe();

        let mut element = built(&page, &page.spec, &probe, true);
        let root = element.downcast_mut::<FrameEnd>().unwrap();
        let container = root.child.downcast_mut::<Stateful<Div>>().unwrap();

        assert_eq!(
            Element_::a11y_role(container),
            Some(accesskit::Role::Document)
        );
    }

    #[gpui_cases]
    #[gpui::test]
    #[case::input("input")]
    #[case::textarea("textarea")]
    fn the_layout_of_a_text_control_is_recorded_before_paint(cx: &mut TestAppContext, tag: &str) {
        // An invisible control is prepainted and never painted.
        let mut tree = VirtualTree::new();
        let control = tree.create_node(tag).unwrap();
        set_style(&mut tree, control, "visibility", "hidden").unwrap();

        let (probe, window) = mounted(cx, tree);
        frame(cx, window);

        assert!(
            probe
                .layouts_of_text_controls
                .borrow()
                .contains_key(&control)
        );
    }

    // State of one test.
    #[allow(clippy::disallowed_types)]
    #[gpui_cases]
    #[gpui::test]
    #[case::a_node_waits(&["option"], 1)]
    #[case::no_node_waits(&[], 0)]
    fn the_end_of_a_frame_asks_for_another_only_when_a_node_waits(
        cx: &mut TestAppContext,
        listed_by_the_owner: &[&str],
        want: usize,
    ) {
        let page = page(&[
            Element(
                "list",
                vec![("role", "listbox"), ("aria-owns", "option")],
                vec![],
            ),
            Element(
                "nav",
                vec![("role", "navigation")],
                vec![Element("option", vec![("role", "option")], vec![])],
            ),
        ]);
        let expected: Vec<_> = listed_by_the_owner
            .iter()
            .map(|name| page.id(name))
            .collect();
        let mut links = page.links();
        arrange(
            &[],
            page.id("list"),
            &[],
            &expected,
            &mut links,
            &PlatformIds::default(),
        );
        let cx = cx.add_empty_window();

        cx.draw(
            gpui::Point::default(),
            gpui::Size::<gpui::Pixels>::default(),
            |_, _| FrameEnd {
                child: gpui::div().into_any_element(),
                links: Rc::new(std::cell::RefCell::new(links)),
                ids: Rc::default(),
            },
        );

        assert_eq!(cx.update(Window::simulate_next_frame), want);
    }

    #[gpui::test]
    fn a_focused_node_without_a_role_takes_a_generic_one(_: &mut TestAppContext) {
        // A foreign element without a `role` attribute has no role at all.
        let mut page = page(&[Element("svg", vec![], vec![])]);
        let svg = page.id("svg");
        // Only a `tabindex` written through the document makes the focus model track the node.
        page.document.set_attribute(svg, "tabindex", "0").unwrap();
        page.document.request_focus(svg, false);
        let _ = page.document.plan_focus_frame();
        page.tree = page.document.accessibility_tree();
        assert_eq!(page.tree.focus(), Some(svg));

        assert_eq!(
            exposed(&page, "svg", false).1,
            Some(accesskit::Role::Section)
        );
    }

    /// An element of `role` that carries nothing else.
    pub(crate) fn data(role: Role) -> ElementData {
        ElementData {
            role: Some(role),
            name: String::new(),
            description: String::new(),
            states: States::default(),
            properties: Properties::default(),
            live: None,
            atomic: None,
            live_text: None,
            focusable: false,
            aria_marked: false,
            range: None,
            text_field: None,
        }
    }

    /// An element of a page: its name, which is also its id, its attributes and its children. An
    /// element named `img`, `input`, `textarea`, `select` or `optgroup` has that tag, one whose
    /// name starts with `option` is an `option`, one named `svg` is an SVG element, and any other
    /// is a `div`. A node named `#text` is a text.
    pub(crate) struct Element<'a>(
        pub(crate) &'a str,
        pub(crate) Vec<(&'a str, &'a str)>,
        pub(crate) Vec<Element<'a>>,
    );

    /// A drawn document with its accessibility tree.
    pub(crate) struct Page {
        pub(crate) document: DocumentState,
        pub(crate) tree: Rc<AccessibilityTree>,
        pub(crate) spec: ElementSpec,
        ids: HashMap<String, NodeId>,
    }

    impl Page {
        pub(crate) fn id(&self, name: &str) -> NodeId {
            self.ids[name]
        }

        pub(crate) fn spec_of(&self, name: &str) -> &ElementSpec {
            fn find(spec: &ElementSpec, id: NodeId) -> Option<&ElementSpec> {
                if spec.id == id {
                    return Some(spec);
                }
                spec.children.iter().find_map(|child| find(child, id))
            }
            find(&self.spec, self.id(name)).unwrap()
        }

        pub(crate) fn links(&self) -> Links {
            Links::new(&self.spec, &self.tree)
        }
    }

    /// The page whose `body` holds `elements`.
    pub(crate) fn page(elements: &[Element]) -> Page {
        fn add(
            tree: &mut VirtualTree,
            parent: NodeId,
            Element(name, attributes, children): &Element,
            ids: &mut HashMap<String, NodeId>,
        ) {
            let tag = match *name {
                "img" | "input" | "textarea" | "select" | "optgroup" | "#text" => name,
                _ if name.starts_with("select") => "select",
                _ if name.starts_with("option") => "option",
                _ => "div",
            };
            let id = if *name == "svg" {
                let svg = Some("http://www.w3.org/2000/svg");
                tree.create_element_ns(svg, None, "svg").unwrap()
            } else {
                tree.create_node(tag).unwrap()
            };
            if *name == "#text" {
                tree.set_data(id, "x").unwrap();
            } else {
                tree.set_attribute(id, "id", *name).unwrap();
            }
            for (key, value) in attributes {
                tree.set_attribute(id, *key, *value).unwrap();
            }
            tree.append_child(parent, id).unwrap();
            ids.insert((*name).to_owned(), id);
            for child in children {
                add(tree, id, child, ids);
            }
        }
        let mut tree = new_document_tree();
        let body = tree.body_element(0).unwrap();
        let mut ids = HashMap::new();
        for element in elements {
            add(&mut tree, body, element, &mut ids);
        }
        let document = DocumentState::from_tree(tree);
        let top = document.tree().document_element().unwrap();
        let spec = build_spec(document.tree(), document.style(), top).unwrap();
        Page {
            tree: document.accessibility_tree(),
            document,
            spec,
            ids,
        }
    }
}
