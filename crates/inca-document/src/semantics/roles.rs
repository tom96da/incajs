// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The roles of WAI-ARIA and HTML-AAM, with what each role says about its name and its children.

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
    use super::*;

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
}
