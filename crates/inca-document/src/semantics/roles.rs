// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The roles of WAI-ARIA and HTML-AAM, with what each role says about its name and its children.

use super::live::Politeness;
use super::properties::Orientation;

/// Where a role takes its accessible name from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NameFrom {
    /// From its content and from the author.
    Contents,
    /// From the author only.
    Author,
    /// The role has no name.
    Prohibited,
}

macro_rules! roles {
    ($($variant:ident = $name:literal, $from:ident;)*) => {
        /// The role of an element: a concrete role of WAI-ARIA, or an element that HTML-AAM maps
        /// to no ARIA role.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Role {
            $(#[doc = concat!("`", $name, "`.")] $variant,)*
            /// An element with no corresponding ARIA role.
            Html(HtmlRole),
        }

        impl Role {
            /// The concrete roles of WAI-ARIA, without the synonyms.
            pub(crate) const ARIA: &'static [Role] = &[$(Role::$variant),*];

            /// The computed role string.
            #[must_use]
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Role::$variant => $name,)*
                    Role::Html(role) => role.as_str(),
                }
            }

            /// Where the role takes its name from. Every [`Role::Html`] takes it from the author.
            #[must_use]
            pub(crate) fn name_from(self) -> NameFrom {
                match self {
                    $(Role::$variant => NameFrom::$from,)*
                    Role::Html(_) => NameFrom::Author,
                }
            }

            /// The concrete role that `token` names, compared ASCII case-insensitively. `img`
            /// reads as `image` and `presentation` as `none`. `None` for an abstract role, an
            /// `html-*` string and an unknown token.
            #[must_use]
            pub(crate) fn from_token(token: &str) -> Option<Role> {
                let token = token.to_ascii_lowercase();
                match token.as_str() {
                    $($name => Some(Role::$variant),)*
                    "img" => Some(Role::Image),
                    "presentation" => Some(Role::None),
                    _ => None,
                }
            }
        }
    };
}

roles! {
    Alert = "alert", Author;
    Alertdialog = "alertdialog", Author;
    Application = "application", Author;
    Article = "article", Author;
    Banner = "banner", Author;
    Blockquote = "blockquote", Author;
    Button = "button", Contents;
    Caption = "caption", Prohibited;
    Cell = "cell", Contents;
    Checkbox = "checkbox", Contents;
    Code = "code", Prohibited;
    Columnheader = "columnheader", Contents;
    Combobox = "combobox", Author;
    Comment = "comment", Contents;
    Complementary = "complementary", Author;
    Contentinfo = "contentinfo", Author;
    Definition = "definition", Prohibited;
    Deletion = "deletion", Prohibited;
    Dialog = "dialog", Author;
    Directory = "directory", Author;
    Document = "document", Author;
    Emphasis = "emphasis", Prohibited;
    Feed = "feed", Author;
    Figure = "figure", Author;
    Form = "form", Author;
    Generic = "generic", Prohibited;
    Grid = "grid", Author;
    Gridcell = "gridcell", Contents;
    Group = "group", Author;
    Heading = "heading", Contents;
    Image = "image", Author;
    Insertion = "insertion", Prohibited;
    Link = "link", Contents;
    List = "list", Author;
    Listbox = "listbox", Author;
    Listitem = "listitem", Author;
    Log = "log", Author;
    Main = "main", Author;
    Mark = "mark", Prohibited;
    Marquee = "marquee", Author;
    Math = "math", Author;
    Menu = "menu", Author;
    Menubar = "menubar", Author;
    Menuitem = "menuitem", Contents;
    Menuitemcheckbox = "menuitemcheckbox", Contents;
    Menuitemradio = "menuitemradio", Contents;
    Meter = "meter", Author;
    Navigation = "navigation", Author;
    None = "none", Prohibited;
    Note = "note", Author;
    Option = "option", Contents;
    Password = "password", Author;
    Paragraph = "paragraph", Prohibited;
    Progressbar = "progressbar", Author;
    Radio = "radio", Contents;
    Radiogroup = "radiogroup", Author;
    Region = "region", Author;
    Row = "row", Contents;
    Rowgroup = "rowgroup", Author;
    Rowheader = "rowheader", Contents;
    Scrollbar = "scrollbar", Author;
    Search = "search", Author;
    Searchbox = "searchbox", Author;
    Sectionfooter = "sectionfooter", Author;
    Sectionheader = "sectionheader", Author;
    Separator = "separator", Author;
    Slider = "slider", Author;
    Spinbutton = "spinbutton", Author;
    Status = "status", Author;
    Strong = "strong", Prohibited;
    Subscript = "subscript", Prohibited;
    Suggestion = "suggestion", Prohibited;
    Superscript = "superscript", Prohibited;
    Switch = "switch", Contents;
    Tab = "tab", Contents;
    Table = "table", Author;
    Tablist = "tablist", Author;
    Tabpanel = "tabpanel", Author;
    Term = "term", Prohibited;
    Text = "text", Contents;
    Textbox = "textbox", Author;
    Time = "time", Prohibited;
    Timer = "timer", Author;
    Toolbar = "toolbar", Author;
    Tooltip = "tooltip", Prohibited;
    Tree = "tree", Author;
    Treegrid = "treegrid", Author;
    Treeitem = "treeitem", Contents;
}

macro_rules! html_roles {
    ($($variant:ident = $name:literal;)*) => {
        /// An element that HTML-AAM maps to no ARIA role, by its computed role string.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum HtmlRole {
            $(#[doc = concat!("`", $name, "`.")] $variant,)*
        }

        impl HtmlRole {
            /// Every value.
            #[cfg(test)]
            const ALL: &'static [HtmlRole] = &[$(HtmlRole::$variant),*];

            /// The computed role string.
            #[must_use]
            pub fn as_str(self) -> &'static str {
                match self {
                    $(HtmlRole::$variant => $name,)*
                }
            }
        }
    };
}

html_roles! {
    Abbr = "html-abbr";
    Audio = "html-audio";
    Canvas = "html-canvas";
    Cite = "html-cite";
    Embed = "html-embed";
    Iframe = "html-iframe";
    Kbd = "html-kbd";
    Label = "html-label";
    Legend = "html-legend";
    Map = "html-map";
    Object = "html-object";
    Rp = "html-rp";
    Rt = "html-rt";
    Ruby = "html-ruby";
    Summary = "html-summary";
    Var = "html-var";
    Video = "html-video";
    InputColor = "html-input-color";
    InputDate = "html-input-date";
    InputDatetimeLocal = "html-input-datetime-local";
    InputFile = "html-input-file";
    InputMonth = "html-input-month";
    InputPassword = "html-input-password";
    InputTime = "html-input-time";
    InputWeek = "html-input-week";
}

/// The ARIA attributes that every element of the base markup takes, without the four whose use
/// as a global is deprecated.
pub(crate) const GLOBAL_ARIA: [&str; 20] = [
    "aria-atomic",
    "aria-braillelabel",
    "aria-brailleroledescription",
    "aria-busy",
    "aria-controls",
    "aria-current",
    "aria-describedby",
    "aria-description",
    "aria-details",
    "aria-dropeffect",
    "aria-flowto",
    "aria-grabbed",
    "aria-hidden",
    "aria-keyshortcuts",
    "aria-label",
    "aria-labelledby",
    "aria-live",
    "aria-owns",
    "aria-relevant",
    "aria-roledescription",
];

/// The ARIA states and properties that only some roles support.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AriaAttribute {
    Checked,
    Pressed,
    Expanded,
    Selected,
    Disabled,
    Invalid,
    Required,
    Readonly,
    Level,
    Haspopup,
    Orientation,
    Multiselectable,
    Modal,
    Placeholder,
    Activedescendant,
}

/// The roles that support each ARIA attribute, by the pinned draft.
mod supported {
    use super::Role;
    use Role::{
        Alertdialog, Application, Button, Checkbox, Columnheader, Combobox, Comment, Dialog, Grid,
        Gridcell, Group, Heading, Link, Listbox, Menu, Menubar, Menuitem, Menuitemcheckbox,
        Menuitemradio, Option, Password, Radio, Radiogroup, Row, Rowheader, Scrollbar, Searchbox,
        Separator, Slider, Spinbutton, Switch, Tab, Tablist, Textbox, Toolbar, Tree, Treegrid,
        Treeitem,
    };

    pub(super) const CHECKED: &[Role] = &[
        Checkbox,
        Menuitemcheckbox,
        Menuitemradio,
        Option,
        Radio,
        Switch,
        Treeitem,
    ];
    pub(super) const PRESSED: &[Role] = &[Button];
    pub(super) const EXPANDED: &[Role] = &[
        Application,
        Button,
        Checkbox,
        Columnheader,
        Combobox,
        Gridcell,
        Link,
        Menuitem,
        Menuitemcheckbox,
        Menuitemradio,
        Row,
        Rowheader,
        Switch,
        Tab,
        Treeitem,
    ];
    pub(super) const SELECTED: &[Role] = &[
        Columnheader,
        Gridcell,
        Option,
        Row,
        Rowheader,
        Tab,
        Treeitem,
    ];
    pub(super) const DISABLED: &[Role] = &[
        Application,
        Button,
        Checkbox,
        Columnheader,
        Combobox,
        Grid,
        Gridcell,
        Group,
        Link,
        Listbox,
        Menu,
        Menubar,
        Menuitem,
        Menuitemcheckbox,
        Menuitemradio,
        Option,
        Radio,
        Radiogroup,
        Row,
        Rowheader,
        Scrollbar,
        Searchbox,
        Separator,
        Slider,
        Spinbutton,
        Switch,
        Tab,
        Tablist,
        Textbox,
        Toolbar,
        Tree,
        Treegrid,
        Treeitem,
    ];
    pub(super) const INVALID: &[Role] = &[
        Application,
        Checkbox,
        Columnheader,
        Combobox,
        Gridcell,
        Listbox,
        Radiogroup,
        Rowheader,
        Searchbox,
        Slider,
        Spinbutton,
        Switch,
        Textbox,
        Tree,
        Treegrid,
    ];
    pub(super) const REQUIRED: &[Role] = &[
        Checkbox,
        Columnheader,
        Combobox,
        Gridcell,
        Listbox,
        Radiogroup,
        Rowheader,
        Searchbox,
        Spinbutton,
        Switch,
        Textbox,
        Tree,
        Treegrid,
    ];
    pub(super) const READONLY: &[Role] = &[
        Checkbox,
        Columnheader,
        Combobox,
        Grid,
        Gridcell,
        Listbox,
        Radiogroup,
        Rowheader,
        Searchbox,
        Slider,
        Spinbutton,
        Switch,
        Textbox,
        Treegrid,
    ];
    pub(super) const LEVEL: &[Role] = &[Comment, Heading, Row, Treeitem];
    pub(super) const HASPOPUP: &[Role] = &[
        Application,
        Button,
        Columnheader,
        Combobox,
        Gridcell,
        Link,
        Menuitem,
        Menuitemcheckbox,
        Menuitemradio,
        Rowheader,
        Searchbox,
        Slider,
        Tab,
        Textbox,
        Treeitem,
    ];
    pub(super) const ORIENTATION: &[Role] = &[
        Listbox, Menu, Menubar, Radiogroup, Scrollbar, Separator, Slider, Tablist, Toolbar, Tree,
        Treegrid,
    ];
    pub(super) const MULTISELECTABLE: &[Role] = &[Grid, Listbox, Tablist, Tree, Treegrid];
    pub(super) const MODAL: &[Role] = &[Alertdialog, Dialog];
    pub(super) const PLACEHOLDER: &[Role] = &[Password, Searchbox, Textbox];
    pub(super) const ACTIVEDESCENDANT: &[Role] = &[
        Application,
        Combobox,
        Grid,
        Group,
        Listbox,
        Menu,
        Menubar,
        Radiogroup,
        Row,
        Searchbox,
        Spinbutton,
        Tablist,
        Textbox,
        Toolbar,
        Tree,
        Treegrid,
    ];
}

impl HtmlRole {
    /// The role whose ARIA attributes an element of this role supports. HTML-AAM maps these
    /// `input` states by the widget that draws them, a text field or a button.
    pub(crate) fn support_role(self) -> Option<Role> {
        match self {
            HtmlRole::InputColor
            | HtmlRole::InputDate
            | HtmlRole::InputDatetimeLocal
            | HtmlRole::InputMonth
            | HtmlRole::InputPassword
            | HtmlRole::InputTime
            | HtmlRole::InputWeek => Some(Role::Textbox),
            HtmlRole::InputFile => Some(Role::Button),
            _ => None,
        }
    }
}

impl Role {
    /// Whether an element of this role supports `attribute`, by the "Supported" and "Required
    /// States and Properties" of the role and its superclass roles in the ARIA draft, less the
    /// prohibited ones.
    pub(crate) fn supports(self, attribute: AriaAttribute) -> bool {
        use AriaAttribute as A;
        if let Role::Html(html) = self {
            return match (html, attribute) {
                (HtmlRole::InputFile, A::Invalid) | (HtmlRole::Summary, A::Expanded) => true,
                (HtmlRole::InputFile, A::Pressed) => false,
                _ => html
                    .support_role()
                    .is_some_and(|role| role.supports(attribute)),
            };
        }
        let roles: &[Role] = match attribute {
            A::Checked => supported::CHECKED,
            A::Pressed => supported::PRESSED,
            A::Expanded => supported::EXPANDED,
            A::Selected => supported::SELECTED,
            A::Disabled => supported::DISABLED,
            A::Invalid => supported::INVALID,
            A::Required => supported::REQUIRED,
            A::Readonly => supported::READONLY,
            A::Level => supported::LEVEL,
            A::Haspopup => supported::HASPOPUP,
            A::Orientation => supported::ORIENTATION,
            A::Multiselectable => supported::MULTISELECTABLE,
            A::Modal => supported::MODAL,
            A::Placeholder => supported::PLACEHOLDER,
            A::Activedescendant => supported::ACTIVEDESCENDANT,
        };
        roles.contains(&self)
    }

    /// Whether the descendants of an element of this role are presentational, by "Children
    /// Presentational" of the ARIA draft.
    pub(crate) fn children_presentational(self) -> bool {
        matches!(
            self,
            Role::Button
                | Role::Checkbox
                | Role::Image
                | Role::Menuitemcheckbox
                | Role::Menuitemradio
                | Role::Meter
                | Role::Option
                | Role::Progressbar
                | Role::Radio
                | Role::Scrollbar
                | Role::Separator
                | Role::Slider
                | Role::Switch
                | Role::Tab
                | Role::Text
        )
    }

    /// The politeness and atomicity of the live region that the role implies.
    pub(crate) fn implicit_live(self) -> Option<(Politeness, bool)> {
        match self {
            Role::Alert => Some((Politeness::Assertive, true)),
            Role::Status => Some((Politeness::Polite, true)),
            Role::Log => Some((Politeness::Polite, false)),
            Role::Marquee | Role::Timer => Some((Politeness::Off, false)),
            _ => None,
        }
    }

    /// The orientation that the role has without `aria-orientation`.
    pub(crate) fn implicit_orientation(self) -> Option<Orientation> {
        match self {
            Role::Listbox | Role::Menu | Role::Scrollbar | Role::Tree => {
                Some(Orientation::Vertical)
            }
            Role::Menubar | Role::Separator | Role::Slider | Role::Tablist | Role::Toolbar => {
                Some(Orientation::Horizontal)
            }
            _ => None,
        }
    }
}

impl Role {
    /// The roles that an element owned by an element of this role may have, which a
    /// presentational element of this role passes `none` to.
    #[must_use]
    pub(crate) fn allowed_children(self) -> &'static [Role] {
        use Role::{
            Article, Caption, Cell, Columnheader, Deletion, Feed, Grid, Gridcell, Group, Insertion,
            List, Listbox, Listitem, Menu, Menubar, Menuitem, Menuitemcheckbox, Menuitemradio,
            Option, Row, Rowgroup, Rowheader, Separator, Suggestion, Tab, Table, Tablist, Tree,
            Treegrid, Treeitem,
        };
        match self {
            List => &[Listitem],
            Table | Grid | Treegrid => &[Caption, Row, Rowgroup],
            Rowgroup => &[Row],
            Row => &[Cell, Columnheader, Gridcell, Rowheader],
            Listbox => &[Option, Group],
            Feed => &[Article],
            Tablist => &[Tab],
            Tree => &[Treeitem],
            Menu | Menubar => &[Group, Menuitem, Menuitemcheckbox, Menuitemradio, Separator],
            Suggestion => &[Insertion, Deletion],
            _ => &[],
        }
    }

    /// Whether the role is an allowed child role of some role.
    pub(crate) fn is_allowed_child(self) -> bool {
        Role::ARIA
            .iter()
            .any(|parent| parent.allowed_children().contains(&self))
    }

    /// Whether an element of this explicit role keeps the children of an element whose implicit
    /// role is `implicit`, being `implicit` or a subclass of it.
    #[must_use]
    pub(crate) fn keeps_children_of(self, implicit: Role) -> bool {
        use Role::{Directory, Feed, Grid, List, Menu, Menubar, Table, Tree, Treegrid};
        self == implicit
            || matches!(
                (self, implicit),
                (Directory | Feed, List)
                    | (Grid | Treegrid, Table)
                    | (Treegrid, Grid | Tree)
                    | (Menubar, Menu)
            )
    }
}

#[cfg(test)]
mod tests {
    use super::AriaAttribute as A;
    use super::*;
    use rstest::rstest;

    #[test]
    fn the_role_tables_hold_the_counts_of_the_pinned_draft() {
        let count = |from| {
            Role::ARIA
                .iter()
                .filter(|role| role.name_from() == from)
                .count()
        };

        assert_eq!(Role::ARIA.len(), 88);
        assert_eq!(HtmlRole::ALL.len(), 25);
        assert_eq!(count(NameFrom::Contents), 19);
        assert_eq!(count(NameFrom::Prohibited), 17);
        assert_eq!(GLOBAL_ARIA.len(), 20);
    }

    #[rstest]
    #[case::checked(
        A::Checked,
        "checkbox menuitemcheckbox menuitemradio option radio switch treeitem"
    )]
    #[case::pressed(A::Pressed, "button")]
    #[case::expanded(
        A::Expanded,
        "application button checkbox columnheader combobox gridcell link menuitem menuitemcheckbox menuitemradio row rowheader switch tab treeitem"
    )]
    #[case::selected(A::Selected, "columnheader gridcell option row rowheader tab treeitem")]
    #[case::disabled(
        A::Disabled,
        "application button checkbox columnheader combobox grid gridcell group link listbox menu menubar menuitem menuitemcheckbox menuitemradio option radio radiogroup row rowheader scrollbar searchbox separator slider spinbutton switch tab tablist textbox toolbar tree treegrid treeitem"
    )]
    #[case::invalid(
        A::Invalid,
        "application checkbox columnheader combobox gridcell listbox radiogroup rowheader searchbox slider spinbutton switch textbox tree treegrid"
    )]
    #[case::required(
        A::Required,
        "checkbox columnheader combobox gridcell listbox radiogroup rowheader searchbox spinbutton switch textbox tree treegrid"
    )]
    #[case::readonly(
        A::Readonly,
        "checkbox columnheader combobox grid gridcell listbox radiogroup rowheader searchbox slider spinbutton switch textbox treegrid"
    )]
    #[case::level(A::Level, "comment heading row treeitem")]
    #[case::haspopup(
        A::Haspopup,
        "application button columnheader combobox gridcell link menuitem menuitemcheckbox menuitemradio rowheader searchbox slider tab textbox treeitem"
    )]
    #[case::activedescendant(
        A::Activedescendant,
        "application combobox grid group listbox menu menubar radiogroup row searchbox spinbutton tablist textbox toolbar tree treegrid"
    )]
    #[case::orientation(
        A::Orientation,
        "listbox menu menubar radiogroup scrollbar separator slider tablist toolbar tree treegrid"
    )]
    #[case::multiselectable(A::Multiselectable, "grid listbox tablist tree treegrid")]
    #[case::modal(A::Modal, "alertdialog dialog")]
    #[case::placeholder(A::Placeholder, "password searchbox textbox")]
    fn a_role_supports_the_attributes_of_the_pinned_draft(
        #[case] attribute: A,
        #[case] roles: &str,
    ) {
        let supporting: Vec<&str> = Role::ARIA
            .iter()
            .filter(|role| role.supports(attribute))
            .map(|role| role.as_str())
            .collect();

        assert_eq!(supporting, roles.split(' ').collect::<Vec<_>>());
    }

    #[test]
    fn the_children_of_exactly_these_roles_are_presentational() {
        let roles: Vec<&str> = Role::ARIA
            .iter()
            .filter(|role| role.children_presentational())
            .map(|role| role.as_str())
            .collect();

        assert_eq!(
            roles.join(" "),
            concat!(
                "button checkbox image menuitemcheckbox menuitemradio meter option progressbar ",
                "radio scrollbar separator slider switch tab text"
            )
        );
    }

    #[rstest]
    #[case::file_input_checked(HtmlRole::InputFile, A::Checked, false)]
    #[case::other_role(HtmlRole::Label, A::Disabled, false)]
    fn an_html_role_takes_the_attributes_of_its_support_role(
        #[case] role: HtmlRole,
        #[case] attribute: A,
        #[case] want: bool,
    ) {
        assert_eq!(Role::Html(role).supports(attribute), want);
    }
}
