// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The platform role of a member of the accessibility tree.

use gpui::accesskit;
use inca_document::{AccessibilityTree, ElementData, HtmlRole, Role};
use inca_node::tree::NodeId;

/// The platform role of the member `id` of `tree`, `None` for an element that gets no platform
/// node. The document element always gets one, so that its children can be edited.
pub(super) fn node_role(
    tree: &AccessibilityTree,
    id: NodeId,
    data: &ElementData,
) -> Option<accesskit::Role> {
    let role = platform_role(data, tree.focus() == Some(id));
    if tree.root() == Some(id) && matches!(role, None | Some(accesskit::Role::Section)) {
        return Some(accesskit::Role::Document);
    }
    role
}

/// The platform role of an element that `data` describes and that is `focused` or not, `None` for
/// an element that gets no platform node.
pub(super) fn platform_role(data: &ElementData, focused: bool) -> Option<accesskit::Role> {
    use accesskit::Role as Kit;
    // A generic element is exposed only when something singles it out.
    let section = || {
        let marked = data.focusable
            || focused
            || data.aria_marked
            || !data.name.is_empty()
            || !data.description.is_empty()
            || data.live.is_some()
            || data.live_text.is_some();
        marked.then_some(Kit::Section)
    };
    let multiline = data
        .text_field
        .as_ref()
        .is_some_and(|field| field.multiline);
    let Some(role) = data.role else {
        return (data.focusable || focused).then_some(Kit::Section);
    };
    match role {
        Role::Combobox if data.text_field.is_some() => Some(Kit::EditableComboBox),
        Role::Textbox if multiline => Some(Kit::MultilineTextInput),
        Role::Generic | Role::Subscript | Role::Superscript => section(),
        Role::Html(role) => html_role(role).or_else(section),
        role => aria_role(role),
    }
}

/// The platform role of an ARIA role whatever its element holds, `None` for a role that has none
/// of its own.
fn aria_role(role: Role) -> Option<accesskit::Role> {
    use accesskit::Role as Kit;
    Some(match role {
        Role::Alert => Kit::Alert,
        Role::Alertdialog => Kit::AlertDialog,
        Role::Application => Kit::Application,
        Role::Article => Kit::Article,
        Role::Banner => Kit::Banner,
        Role::Blockquote => Kit::Blockquote,
        Role::Button => Kit::Button,
        Role::Caption => Kit::Caption,
        Role::Cell => Kit::Cell,
        Role::Checkbox => Kit::CheckBox,
        Role::Code => Kit::Code,
        Role::Columnheader => Kit::ColumnHeader,
        Role::Combobox => Kit::ComboBox,
        Role::Comment => Kit::Comment,
        Role::Complementary => Kit::Complementary,
        Role::Contentinfo => Kit::ContentInfo,
        Role::Definition => Kit::Definition,
        Role::Deletion => Kit::ContentDeletion,
        Role::Dialog => Kit::Dialog,
        Role::Directory | Role::List => Kit::List,
        Role::Document => Kit::Document,
        Role::Emphasis => Kit::Emphasis,
        Role::Feed => Kit::Feed,
        Role::Figure => Kit::Figure,
        Role::Form => Kit::Form,
        Role::Grid => Kit::Grid,
        Role::Gridcell => Kit::GridCell,
        Role::Group => Kit::Group,
        Role::Heading => Kit::Heading,
        Role::Image => Kit::Image,
        Role::Insertion => Kit::ContentInsertion,
        Role::Link => Kit::Link,
        Role::Listbox => Kit::ListBox,
        Role::Listitem => Kit::ListItem,
        Role::Log => Kit::Log,
        Role::Main => Kit::Main,
        Role::Mark => Kit::Mark,
        Role::Marquee => Kit::Marquee,
        Role::Math => Kit::Math,
        Role::Menu => Kit::Menu,
        Role::Menubar => Kit::MenuBar,
        Role::Menuitem => Kit::MenuItem,
        Role::Menuitemcheckbox => Kit::MenuItemCheckBox,
        Role::Menuitemradio => Kit::MenuItemRadio,
        Role::Meter => Kit::Meter,
        Role::Navigation => Kit::Navigation,
        Role::Note => Kit::Note,
        Role::Option => Kit::ListBoxOption,
        Role::Paragraph => Kit::Paragraph,
        Role::Password => Kit::PasswordInput,
        Role::Progressbar => Kit::ProgressIndicator,
        Role::Radio => Kit::RadioButton,
        Role::Radiogroup => Kit::RadioGroup,
        Role::Region => Kit::Region,
        Role::Row => Kit::Row,
        Role::Rowgroup => Kit::RowGroup,
        Role::Rowheader => Kit::RowHeader,
        Role::Scrollbar => Kit::ScrollBar,
        Role::Search => Kit::Search,
        Role::Searchbox => Kit::SearchInput,
        Role::Sectionfooter => Kit::SectionFooter,
        Role::Sectionheader => Kit::SectionHeader,
        Role::Separator => Kit::Splitter,
        Role::Slider => Kit::Slider,
        Role::Spinbutton => Kit::SpinButton,
        Role::Status => Kit::Status,
        Role::Strong => Kit::Strong,
        Role::Suggestion => Kit::Suggestion,
        Role::Switch => Kit::Switch,
        Role::Tab => Kit::Tab,
        Role::Table => Kit::Table,
        Role::Tablist => Kit::TabList,
        Role::Tabpanel => Kit::TabPanel,
        Role::Term => Kit::Term,
        Role::Text => Kit::Label,
        Role::Textbox => Kit::TextInput,
        Role::Time => Kit::Time,
        Role::Timer => Kit::Timer,
        Role::Toolbar => Kit::Toolbar,
        Role::Tooltip => Kit::Tooltip,
        Role::Tree => Kit::Tree,
        Role::Treegrid => Kit::TreeGrid,
        Role::Treeitem => Kit::TreeItem,
        Role::Generic | Role::Subscript | Role::Superscript | Role::None | Role::Html(_) => {
            return None;
        }
    })
}

/// The platform role of an element that has no ARIA role, `None` for one of the generic family.
fn html_role(role: HtmlRole) -> Option<accesskit::Role> {
    use accesskit::Role as Kit;
    Some(match role {
        HtmlRole::Abbr => Kit::Abbr,
        HtmlRole::Audio => Kit::Audio,
        HtmlRole::Canvas => Kit::Canvas,
        HtmlRole::Iframe => Kit::Iframe,
        HtmlRole::Label => Kit::Label,
        HtmlRole::Legend => Kit::Legend,
        HtmlRole::Ruby => Kit::Ruby,
        HtmlRole::Video => Kit::Video,
        HtmlRole::Embed => Kit::EmbeddedObject,
        HtmlRole::Object => Kit::PluginObject,
        HtmlRole::Summary => Kit::DisclosureTriangle,
        HtmlRole::InputColor => Kit::ColorWell,
        HtmlRole::InputDate => Kit::DateInput,
        HtmlRole::InputDatetimeLocal => Kit::DateTimeInput,
        HtmlRole::InputMonth => Kit::MonthInput,
        HtmlRole::InputTime => Kit::TimeInput,
        HtmlRole::InputWeek => Kit::WeekInput,
        HtmlRole::InputFile => Kit::Button,
        HtmlRole::InputPassword => Kit::PasswordInput,
        HtmlRole::Cite
        | HtmlRole::Kbd
        | HtmlRole::Map
        | HtmlRole::Rp
        | HtmlRole::Rt
        | HtmlRole::Var => return None,
    })
}

#[cfg(test)]
mod tests {
    use gpui::accesskit;
    use inca_document::{ElementData, HtmlRole, Politeness, Role, TextField};
    use rstest::rstest;

    use super::platform_role;
    use crate::a11y::tests::data;

    fn field(multiline: bool) -> TextField {
        TextField {
            value: String::new(),
            anchor: 0,
            caret: 0,
            multiline,
            password: false,
        }
    }

    #[rstest]
    #[case::same_name(Role::Button, accesskit::Role::Button)]
    #[case::renamed(Role::Option, accesskit::Role::ListBoxOption)]
    #[case::html(Role::Html(HtmlRole::Summary), accesskit::Role::DisclosureTriangle)]
    fn a_role_maps_to_its_platform_role(#[case] role: Role, #[case] want: accesskit::Role) {
        assert_eq!(platform_role(&data(role), false), Some(want));
    }

    #[rstest]
    #[case::multiline(true, accesskit::Role::MultilineTextInput)]
    #[case::one_line(false, accesskit::Role::TextInput)]
    fn a_textbox_follows_its_lines(#[case] multiline: bool, #[case] want: accesskit::Role) {
        let data = ElementData {
            text_field: Some(field(multiline)),
            ..data(Role::Textbox)
        };
        assert_eq!(platform_role(&data, false), Some(want));
    }

    #[rstest]
    #[case::with_text(Some(field(false)), accesskit::Role::EditableComboBox)]
    #[case::without(None, accesskit::Role::ComboBox)]
    fn a_combobox_with_a_text_field_is_editable(
        #[case] text_field: Option<TextField>,
        #[case] want: accesskit::Role,
    ) {
        let data = ElementData {
            text_field,
            ..data(Role::Combobox)
        };
        assert_eq!(platform_role(&data, false), Some(want));
    }

    #[rstest]
    #[case::focusable(|d: &mut ElementData| d.focusable = true)]
    #[case::aria_marked(|d: &mut ElementData| d.aria_marked = true)]
    #[case::named(|d: &mut ElementData| d.name = "n".to_owned())]
    #[case::described(|d: &mut ElementData| d.description = "d".to_owned())]
    #[case::live(|d: &mut ElementData| d.live = Some(Politeness::Polite))]
    #[case::announcing(|d: &mut ElementData| d.live_text = Some("a".to_owned()))]
    fn a_generic_element_that_something_singles_out_is_a_section(
        #[case] mark: fn(&mut ElementData),
    ) {
        let mut data = data(Role::Generic);
        mark(&mut data);
        assert_eq!(platform_role(&data, false), Some(accesskit::Role::Section));
    }

    #[test]
    fn a_focused_generic_element_is_a_section() {
        let data = data(Role::Generic);
        assert_eq!(platform_role(&data, true), Some(accesskit::Role::Section));
    }

    #[rstest]
    #[case::generic(Role::Generic)]
    #[case::subscript(Role::Subscript)]
    #[case::kbd(Role::Html(HtmlRole::Kbd))]
    #[case::rt(Role::Html(HtmlRole::Rt))]
    fn an_unmarked_element_of_the_generic_family_has_no_role(#[case] role: Role) {
        assert_eq!(platform_role(&data(role), false), None);
    }

    #[rstest]
    #[case::subscript(Role::Subscript)]
    #[case::kbd(Role::Html(HtmlRole::Kbd))]
    #[case::rt(Role::Html(HtmlRole::Rt))]
    fn a_marked_element_of_the_generic_family_is_a_section(#[case] role: Role) {
        let data = ElementData {
            aria_marked: true,
            ..data(role)
        };
        assert_eq!(platform_role(&data, false), Some(accesskit::Role::Section));
    }

    #[rstest]
    #[case::focusable(true, false, Some(accesskit::Role::Section))]
    #[case::focused(false, true, Some(accesskit::Role::Section))]
    #[case::neither(false, false, None)]
    fn an_element_without_a_role_gets_a_node_only_when_it_takes_focus(
        #[case] focusable: bool,
        #[case] focused: bool,
        #[case] want: Option<accesskit::Role>,
    ) {
        let data = ElementData {
            role: None,
            focusable,
            aria_marked: true,
            ..data(Role::Generic)
        };
        assert_eq!(platform_role(&data, focused), want);
    }

    #[test]
    fn the_none_role_gets_no_node() {
        assert_eq!(platform_role(&data(Role::None), false), None);
    }
}
