// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! The implicit role of an HTML element, by the element role mappings of HTML-AAM.

use inca_node::tree::{NodeId, VirtualNode, VirtualTree};

use super::aria::elements_with_ids;
use super::role::role_tokens;
use super::roles::{HtmlRole, Role};
use super::tab_index::{is_summary_of_details, parse_integer_saturating};
use super::table::{Header, header_kind};
use crate::DocumentState;

/// Whether a role that depends on a name computes that name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Named {
    /// The name is computed.
    Compute,
    /// The element is taken to have no name, as inside the name computation.
    Without,
}

/// The state of the `type` attribute of an `input`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InputKind {
    Hidden,
    Text,
    Search,
    Telephone,
    Url,
    Email,
    Password,
    Date,
    Month,
    Week,
    Time,
    LocalDateTime,
    Number,
    Range,
    Color,
    Checkbox,
    Radio,
    File,
    Submit,
    Image,
    Reset,
    Button,
}

/// The state of the `type` attribute of `input`, read ASCII case-insensitively. A missing or
/// unknown value is the Text state.
pub(crate) fn input_kind(input: &VirtualNode) -> InputKind {
    let kind = input
        .attributes()
        .get("type")
        .map(|value| value.text().to_ascii_lowercase());
    match kind.as_deref() {
        Some("hidden") => InputKind::Hidden,
        Some("search") => InputKind::Search,
        Some("tel") => InputKind::Telephone,
        Some("url") => InputKind::Url,
        Some("email") => InputKind::Email,
        Some("password") => InputKind::Password,
        Some("date") => InputKind::Date,
        Some("month") => InputKind::Month,
        Some("week") => InputKind::Week,
        Some("time") => InputKind::Time,
        Some("datetime-local") => InputKind::LocalDateTime,
        Some("number") => InputKind::Number,
        Some("range") => InputKind::Range,
        Some("color") => InputKind::Color,
        Some("checkbox") => InputKind::Checkbox,
        Some("radio") => InputKind::Radio,
        Some("file") => InputKind::File,
        Some("submit") => InputKind::Submit,
        Some("image") => InputKind::Image,
        Some("reset") => InputKind::Reset,
        Some("button") => InputKind::Button,
        _ => InputKind::Text,
    }
}

/// The implicit role of the HTML element `id`. `None` for a node that is no element of the HTML
/// namespace.
pub(crate) fn implicit_role(state: &DocumentState, id: NodeId, named: Named) -> Option<Role> {
    let tree = state.tree();
    let element = tree.get(id).filter(|node| node.in_html_namespace())?;
    let named_as = |role| named == Named::Compute && !state.name_as(id, role).is_empty();
    Some(match element.local_name() {
        "address" | "details" | "fieldset" | "hgroup" | "optgroup" => Role::Group,
        "article" => Role::Article,
        "blockquote" => Role::Blockquote,
        "button" => Role::Button,
        "caption" | "figcaption" => Role::Caption,
        "code" => Role::Code,
        "datalist" => Role::Listbox,
        "dd" => Role::Definition,
        "del" | "s" => Role::Deletion,
        "dfn" | "dt" => Role::Term,
        "dialog" => Role::Dialog,
        "dir" | "dl" | "menu" | "ol" | "ul" => Role::List,
        "em" => Role::Emphasis,
        "figure" => Role::Figure,
        "form" => Role::Form,
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => Role::Heading,
        "hr" => Role::Separator,
        "ins" => Role::Insertion,
        "li" => Role::Listitem,
        "main" => Role::Main,
        "mark" => Role::Mark,
        "meter" => Role::Meter,
        "nav" => Role::Navigation,
        "option" => Role::Option,
        "output" => Role::Status,
        "p" => Role::Paragraph,
        "progress" => Role::Progressbar,
        "search" => Role::Search,
        "strong" => Role::Strong,
        "sub" => Role::Subscript,
        "sup" => Role::Superscript,
        "table" => Role::Table,
        "tbody" | "tfoot" | "thead" => Role::Rowgroup,
        "textarea" => Role::Textbox,
        "time" => Role::Time,
        "tr" => Role::Row,
        "a" if element.is_link() => Role::Link,
        "area" if element.attributes().contains_key("href") => Role::Link,
        "aside" => match scope_of(tree, id) {
            Scope::Body | Scope::Main => Role::Complementary,
            Scope::Sectioning if named_as(Role::Complementary) => Role::Complementary,
            Scope::Sectioning => Role::Generic,
        },
        "header" if scope_of(tree, id) == Scope::Body => Role::Banner,
        "header" => Role::Sectionheader,
        "footer" if scope_of(tree, id) == Scope::Body => Role::Contentinfo,
        "footer" => Role::Sectionfooter,
        "section" if named_as(Role::Region) => Role::Region,
        "img" => img_role(state, id, element, named),
        "input" => input_role(tree, id, element),
        "select" => select_role(element),
        "summary" if is_summary_of_details(tree, id, element) => Role::Html(HtmlRole::Summary),
        "td" if in_grid(state, id, named) => Role::Gridcell,
        "td" => Role::Cell,
        "th" => match header_kind(tree, id) {
            Some(Header::Column) => Role::Columnheader,
            Some(Header::Row) => Role::Rowheader,
            None if in_grid(state, id, named) => Role::Gridcell,
            None => Role::Cell,
        },
        name => html_role(name).map_or(Role::Generic, Role::Html),
    })
}

/// The role of an element that HTML-AAM maps to no ARIA role, by its local name.
fn html_role(name: &str) -> Option<HtmlRole> {
    Some(match name {
        "abbr" => HtmlRole::Abbr,
        "audio" => HtmlRole::Audio,
        "canvas" => HtmlRole::Canvas,
        "cite" => HtmlRole::Cite,
        "embed" => HtmlRole::Embed,
        "iframe" => HtmlRole::Iframe,
        "kbd" => HtmlRole::Kbd,
        "label" => HtmlRole::Label,
        "legend" => HtmlRole::Legend,
        "map" => HtmlRole::Map,
        "object" => HtmlRole::Object,
        "rp" => HtmlRole::Rp,
        "rt" => HtmlRole::Rt,
        "ruby" => HtmlRole::Ruby,
        "var" => HtmlRole::Var,
        "video" => HtmlRole::Video,
        _ => return None,
    })
}

/// `none` for an `img` whose `alt` is empty after trimming and that has no name from
/// `aria-labelledby` or `aria-label`, else `image`.
fn img_role(state: &DocumentState, id: NodeId, img: &VirtualNode, named: Named) -> Role {
    let empty_alt = img
        .attributes()
        .get("alt")
        .is_some_and(|alt| alt.text().trim_ascii().is_empty());
    if empty_alt && !(named == Named::Compute && state.has_author_name(id)) {
        Role::None
    } else {
        Role::Image
    }
}

fn input_role(tree: &VirtualTree, id: NodeId, input: &VirtualNode) -> Role {
    match input_kind(input) {
        InputKind::Button | InputKind::Image | InputKind::Reset | InputKind::Submit => Role::Button,
        InputKind::Checkbox => Role::Checkbox,
        InputKind::Radio => Role::Radio,
        InputKind::Range => Role::Slider,
        InputKind::Number => Role::Spinbutton,
        InputKind::Search
        | InputKind::Text
        | InputKind::Telephone
        | InputKind::Url
        | InputKind::Email
            if has_suggestions(tree, id, input) =>
        {
            Role::Combobox
        }
        InputKind::Search => Role::Searchbox,
        InputKind::Text | InputKind::Telephone | InputKind::Url | InputKind::Email => Role::Textbox,
        InputKind::Hidden => Role::Generic,
        InputKind::Color => Role::Html(HtmlRole::InputColor),
        InputKind::Date => Role::Html(HtmlRole::InputDate),
        InputKind::LocalDateTime => Role::Html(HtmlRole::InputDatetimeLocal),
        InputKind::File => Role::Html(HtmlRole::InputFile),
        InputKind::Month => Role::Html(HtmlRole::InputMonth),
        InputKind::Password => Role::Html(HtmlRole::InputPassword),
        InputKind::Time => Role::Html(HtmlRole::InputTime),
        InputKind::Week => Role::Html(HtmlRole::InputWeek),
    }
}

/// Whether the `list` of `input` names a `datalist`, by the first element with that ID in its
/// tree.
fn has_suggestions(tree: &VirtualTree, id: NodeId, input: &VirtualNode) -> bool {
    let Some(list) = input.attributes().get("list") else {
        return false;
    };
    let root = tree.ancestors(id).last().unwrap_or(id);
    elements_with_ids(tree, root, &[list.text().as_str()])
        .first()
        .and_then(|&found| tree.get(found))
        .is_some_and(|found| found.is_html("datalist"))
}

/// `listbox` for a `select` with `multiple` or a display size above 1, else `combobox`.
fn select_role(select: &VirtualNode) -> Role {
    if select.attributes().contains_key("multiple") || display_size(select) > 1 {
        Role::Listbox
    } else {
        Role::Combobox
    }
}

/// The display size of a `select` without `multiple`: its `size` parsed as a non-negative
/// integer, else 1.
pub(super) fn display_size(select: &VirtualNode) -> i32 {
    select
        .attributes()
        .get("size")
        .and_then(|size| parse_integer_saturating(&size.text()))
        .filter(|&size| size >= 0)
        .unwrap_or(1)
}

/// Whether the nearest `table` ancestor of `id` has the role `grid` or `treegrid`.
fn in_grid(state: &DocumentState, id: NodeId, named: Named) -> bool {
    let tree = state.tree();
    tree.ancestors(id)
        .skip(1)
        .find(|&ancestor| tree.get(ancestor).is_some_and(|node| node.is_html("table")))
        .and_then(|table| state.role_with(table, named))
        .is_some_and(|role| matches!(role, Role::Grid | Role::Treegrid))
}

/// What a `header`, `footer` or `aside` is scoped to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    Body,
    Main,
    Sectioning,
}

/// The scope of `id`, from its nearest ancestor that is `main`, a sectioning content element, or an
/// element whose explicit role is `main`, `article`, `complementary` or `navigation`. `Body`
/// without one.
fn scope_of(tree: &VirtualTree, id: NodeId) -> Scope {
    for ancestor in tree
        .ancestors(id)
        .skip(1)
        .filter_map(|ancestor| tree.get(ancestor))
    {
        if ancestor.is_html("main") {
            return Scope::Main;
        }
        if ["article", "aside", "nav", "section"]
            .iter()
            .any(|&name| ancestor.is_html(name))
        {
            return Scope::Sectioning;
        }
        match role_tokens(ancestor).next() {
            Some(Role::Main) => return Scope::Main,
            Some(Role::Article | Role::Complementary | Role::Navigation) => {
                return Scope::Sectioning;
            }
            _ => {}
        }
    }
    Scope::Body
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crate::tests::{BODY, DOCUMENT_ELEMENT, page, role_of};
    use inca_node::tree::NodeId;
    use rstest::rstest;

    /// `<tag id="t"></tag>` inside `before` and `after`.
    fn element(before: &str, tag: &str, after: &str) -> String {
        format!(r#"{before}<{tag} id="t"></{tag}>{after}"#)
    }

    #[rstest]
    #[case("", "address", "", "group")]
    #[case("", "article", "", "article")]
    #[case("", "blockquote", "", "blockquote")]
    #[case("", "button", "", "button")]
    #[case("<table>", "caption", "</table>", "caption")]
    #[case("", "code", "", "code")]
    #[case("", "datalist", "", "listbox")]
    #[case("", "dd", "", "definition")]
    #[case("", "del", "", "deletion")]
    #[case("", "details", "", "group")]
    #[case("", "dfn", "", "term")]
    #[case("", "dialog", "", "dialog")]
    #[case("", "dir", "", "list")]
    #[case("", "div", "", "generic")]
    #[case("", "dl", "", "list")]
    #[case("", "dt", "", "term")]
    #[case("", "em", "", "emphasis")]
    #[case("", "fieldset", "", "group")]
    #[case("", "figcaption", "", "caption")]
    #[case("", "figure", "", "figure")]
    #[case("", "form", "", "form")]
    #[case("", "h1", "", "heading")]
    #[case("", "h2", "", "heading")]
    #[case("", "h3", "", "heading")]
    #[case("", "h4", "", "heading")]
    #[case("", "h5", "", "heading")]
    #[case("", "h6", "", "heading")]
    #[case("", "hgroup", "", "group")]
    #[case("", "hr", "", "separator")]
    #[case("", "ins", "", "insertion")]
    #[case("", "li", "", "listitem")]
    #[case("", "main", "", "main")]
    #[case("", "mark", "", "mark")]
    #[case("", "menu", "", "list")]
    #[case("", "meter", "", "meter")]
    #[case("", "nav", "", "navigation")]
    #[case("", "ol", "", "list")]
    #[case("<select>", "optgroup", "</select>", "group")]
    #[case("", "output", "", "status")]
    #[case("", "p", "", "paragraph")]
    #[case("", "progress", "", "progressbar")]
    #[case("", "s", "", "deletion")]
    #[case("", "search", "", "search")]
    #[case("", "strong", "", "strong")]
    #[case("", "sub", "", "subscript")]
    #[case("", "sup", "", "superscript")]
    #[case("", "table", "", "table")]
    #[case("<table>", "tbody", "</table>", "rowgroup")]
    #[case("", "textarea", "", "textbox")]
    #[case("<table>", "tfoot", "</table>", "rowgroup")]
    #[case("<table>", "thead", "</table>", "rowgroup")]
    #[case("", "time", "", "time")]
    #[case("<table>", "tr", "</table>", "row")]
    #[case("", "ul", "", "list")]
    #[case("", "b", "", "generic")]
    #[case("", "bdi", "", "generic")]
    #[case("", "bdo", "", "generic")]
    #[case("", "data", "", "generic")]
    #[case("", "i", "", "generic")]
    #[case("", "pre", "", "generic")]
    #[case("", "q", "", "generic")]
    #[case("", "samp", "", "generic")]
    #[case("", "small", "", "generic")]
    #[case("", "span", "", "generic")]
    #[case("", "u", "", "generic")]
    fn an_html_element_has_the_role_of_its_fixed_row(
        #[case] before: &str,
        #[case] tag: &str,
        #[case] after: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(&element(before, tag, after)), Some(want));
    }

    #[rstest]
    #[case::html(DOCUMENT_ELEMENT)]
    #[case::body(BODY)]
    fn html_and_body_are_generic(#[case] element: NodeId) {
        let (document, _) = page("");

        assert_eq!(document.role(element).unwrap().as_str(), "generic");
    }

    #[rstest]
    #[case("", "abbr", "", "html-abbr")]
    #[case("", "audio", "", "html-audio")]
    #[case("", "canvas", "", "html-canvas")]
    #[case("", "cite", "", "html-cite")]
    #[case("", "embed", "", "html-embed")]
    #[case("", "iframe", "", "html-iframe")]
    #[case("", "kbd", "", "html-kbd")]
    #[case("", "label", "", "html-label")]
    #[case("", "legend", "", "html-legend")]
    #[case("", "map", "", "html-map")]
    #[case("", "object", "", "html-object")]
    #[case("<ruby>", "rp", "</ruby>", "html-rp")]
    #[case("<ruby>", "rt", "</ruby>", "html-rt")]
    #[case("", "ruby", "", "html-ruby")]
    #[case("", "var", "", "html-var")]
    #[case("", "video", "", "html-video")]
    #[case("", "base", "", "generic")]
    #[case("", "br", "", "generic")]
    #[case("<table><colgroup>", "col", "</colgroup></table>", "generic")]
    #[case("<table>", "colgroup", "</table>", "generic")]
    #[case("", "link", "", "generic")]
    #[case("", "meta", "", "generic")]
    #[case("", "noscript", "", "generic")]
    #[case("", "param", "", "generic")]
    #[case("", "picture", "", "generic")]
    #[case("", "script", "", "generic")]
    #[case("", "slot", "", "generic")]
    #[case("", "source", "", "generic")]
    #[case("", "style", "", "generic")]
    #[case("", "template", "", "generic")]
    #[case("", "title", "", "generic")]
    #[case("", "track", "", "generic")]
    #[case("", "wbr", "", "generic")]
    fn an_element_with_no_aria_role_maps_to_its_html_string_or_generic(
        #[case] before: &str,
        #[case] tag: &str,
        #[case] after: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(&element(before, tag, after)), Some(want));
    }

    #[test]
    fn head_is_generic() {
        let (document, _) = page("");
        let head = document.tree().head_element(document.document()).unwrap();

        assert_eq!(document.role(head).unwrap().as_str(), "generic");
    }

    #[rstest]
    #[case::a_href(r#"<a id="t" href="/"></a>"#, "link")]
    #[case::a(r#"<a id="t"></a>"#, "generic")]
    #[case::area_href(r#"<area id="t" href="/">"#, "link")]
    #[case::area(r#"<area id="t">"#, "generic")]
    #[case::unknown(r#"<foo id="t"></foo>"#, "generic")]
    #[case::custom(r#"<x-foo id="t"></x-foo>"#, "generic")]
    #[case::section(r#"<section id="t"></section>"#, "generic")]
    #[case::named_section(r#"<section id="t" aria-label="s"></section>"#, "region")]
    fn an_element_takes_its_role_from_its_attributes(#[case] markup: &str, #[case] want: &str) {
        assert_eq!(role_of(markup), Some(want));
    }

    #[rstest]
    #[case::body("", "", "complementary")]
    #[case::main("<main>", "</main>", "complementary")]
    #[case::article("<article>", "</article>", "generic")]
    #[case::div_article(r#"<div role="article">"#, "</div>", "generic")]
    #[case::div_main(r#"<div role="main">"#, "</div>", "complementary")]
    #[case::div_complementary(r#"<div role="complementary">"#, "</div>", "generic")]
    #[case::div_navigation(r#"<div role="navigation">"#, "</div>", "generic")]
    fn an_aside_is_complementary_by_its_scope(
        #[case] before: &str,
        #[case] after: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(&element(before, "aside", after)), Some(want));
    }

    #[test]
    fn a_named_aside_in_an_article_is_complementary() {
        assert_eq!(
            role_of(r#"<article><aside id="t" aria-label="n"></aside></article>"#),
            Some("complementary")
        );
    }

    #[rstest]
    #[case::body("", "", "banner")]
    #[case::article("<article>", "</article>", "sectionheader")]
    #[case::main("<main>", "</main>", "sectionheader")]
    #[case::div_article(r#"<div role="article">"#, "</div>", "sectionheader")]
    #[case::div_main(r#"<div role="main">"#, "</div>", "sectionheader")]
    #[case::named_region(r#"<div role="region" aria-label="r">"#, "</div>", "banner")]
    #[case::div_in_section("<section><div>", "</div></section>", "sectionheader")]
    #[case::div_complementary(r#"<div role="complementary">"#, "</div>", "sectionheader")]
    #[case::div_navigation(r#"<div role="navigation">"#, "</div>", "sectionheader")]
    fn a_header_takes_its_role_from_its_scope(
        #[case] before: &str,
        #[case] after: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(&element(before, "header", after)), Some(want));
    }

    #[rstest]
    #[case::body("", "", "contentinfo")]
    #[case::article("<article>", "</article>", "sectionfooter")]
    #[case::main("<main>", "</main>", "sectionfooter")]
    #[case::div_article(r#"<div role="article">"#, "</div>", "sectionfooter")]
    #[case::div_main(r#"<div role="main">"#, "</div>", "sectionfooter")]
    #[case::div_in_section("<section><div>", "</div></section>", "sectionfooter")]
    #[case::div_complementary(r#"<div role="complementary">"#, "</div>", "sectionfooter")]
    #[case::div_navigation(r#"<div role="navigation">"#, "</div>", "sectionfooter")]
    fn a_footer_takes_its_role_from_its_scope(
        #[case] before: &str,
        #[case] after: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(&element(before, "footer", after)), Some(want));
    }

    #[rstest]
    #[case::text_alt(r#"<img id="t" alt="x">"#, "image")]
    #[case::empty_alt(r#"<img id="t" alt="">"#, "none")]
    #[case::blank_alt(r#"<img id="t" alt=" ">"#, "none")]
    #[case::empty_alt_with_aria_label(r#"<img id="t" alt="" aria-label="x">"#, "image")]
    #[case::empty_alt_with_title(r#"<img id="t" alt="" title="t">"#, "none")]
    #[case::no_alt(r#"<img id="t">"#, "image")]
    fn an_img_with_an_empty_alt_and_no_author_name_is_none(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(markup), Some(want));
    }

    #[rstest]
    #[case("hidden", "generic")]
    #[case("text", "textbox")]
    #[case("search", "searchbox")]
    #[case("tel", "textbox")]
    #[case("url", "textbox")]
    #[case("email", "textbox")]
    #[case("password", "html-input-password")]
    #[case("date", "html-input-date")]
    #[case("month", "html-input-month")]
    #[case("week", "html-input-week")]
    #[case("time", "html-input-time")]
    #[case("datetime-local", "html-input-datetime-local")]
    #[case("number", "spinbutton")]
    #[case("range", "slider")]
    #[case("color", "html-input-color")]
    #[case("checkbox", "checkbox")]
    #[case("radio", "radio")]
    #[case("file", "html-input-file")]
    #[case("submit", "button")]
    #[case("image", "button")]
    #[case("reset", "button")]
    #[case("button", "button")]
    #[case("TEXT", "textbox")]
    #[case("nope", "textbox")]
    fn an_input_takes_its_role_from_its_type(#[case] kind: &str, #[case] want: &str) {
        assert_eq!(
            role_of(&format!(r#"<input id="t" type="{kind}">"#)),
            Some(want)
        );
    }

    #[rstest]
    #[case::no_type(r#"<input id="t">"#, "textbox")]
    #[case::list_datalist(r#"<input id="t" list="l"><datalist id="l"></datalist>"#, "combobox")]
    #[case::list_div(r#"<input id="t" list="l"><div id="l"></div>"#, "textbox")]
    #[case::list_nothing(r#"<input id="t" list="l">"#, "textbox")]
    #[case::number_list(
        r#"<input id="t" type="number" list="l"><datalist id="l"></datalist>"#,
        "spinbutton"
    )]
    #[case::select(r#"<select id="t"></select>"#, "combobox")]
    #[case::select_multiple(r#"<select id="t" multiple></select>"#, "listbox")]
    #[case::select_size(r#"<select id="t" size="4"></select>"#, "listbox")]
    #[case::select_size_past_i32(r#"<select id="t" size="2147483648"></select>"#, "listbox")]
    #[case::select_size_one(r#"<select id="t" size="1"></select>"#, "combobox")]
    fn a_form_control_with_suggestions_or_several_rows_is_a_box(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(markup), Some(want));
    }

    #[rstest]
    #[case::select("<select>", "</select>")]
    #[case::datalist("<datalist>", "</datalist>")]
    #[case::optgroup("<select><optgroup>", "</optgroup></select>")]
    #[case::div("<div>", "</div>")]
    #[case::ul("<ul>", "</ul>")]
    fn an_option_is_an_option_anywhere(#[case] before: &str, #[case] after: &str) {
        assert_eq!(role_of(&element(before, "option", after)), Some("option"));
    }

    #[rstest]
    #[case::first(r#"<details><summary id="t"></summary></details>"#, "html-summary")]
    #[case::second(
        r#"<details><summary></summary><summary id="t"></summary></details>"#,
        "generic"
    )]
    #[case::outside(r#"<summary id="t"></summary>"#, "generic")]
    #[case::td(r#"<table><tr><td id="t"></td></tr></table>"#, "cell")]
    #[case::td_grid(r#"<table role="grid"><tr><td id="t"></td></tr></table>"#, "gridcell")]
    #[case::td_treegrid(
        r#"<table role="treegrid"><tr><td id="t"></td></tr></table>"#,
        "gridcell"
    )]
    fn a_summary_and_a_td_take_their_role_from_their_ancestors(
        #[case] markup: &str,
        #[case] want: &str,
    ) {
        assert_eq!(role_of(markup), Some(want));
    }
}
