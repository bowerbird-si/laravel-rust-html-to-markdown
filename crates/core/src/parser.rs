use crate::{
    HtmlToMarkdownError,
    dom::{Document, Node, NodeId},
    syntax::{ascii_trim, table_tag},
};
use html5ever::{
    Attribute, LocalName, QualName, TokenizerResult,
    buffer_queue::BufferQueue,
    ns,
    tendril::StrTendril,
    tokenizer::{TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts},
    tree_builder::{ElementFlags, NodeOrText, QuirksMode, TreeBuilder, TreeBuilderOpts, TreeSink},
};
use std::{
    borrow::Cow,
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
};

struct Handle {
    id: NodeId,
    name: QualName,
    math: bool,
}
type Id = Rc<Handle>;

struct Arena {
    doc: RefCell<Document>,
    start: RefCell<Option<LocalName>>,
    body_seen: Cell<bool>,
    restore_name: RefCell<Option<(LocalName, LocalName)>>,
    pi: Cell<bool>,
    attr_names: RefCell<HashMap<NodeId, HashSet<String>>>,
    #[cfg(test)]
    attr_merge_checks: Cell<usize>,
}

fn pseudo() -> QualName {
    QualName::new(None, ns!(), LocalName::from(""))
}

impl Arena {
    fn add(&self, node: Node, name: QualName, math: bool) -> Id {
        Rc::new(Handle {
            id: self.doc.borrow_mut().push(node),
            name,
            math,
        })
    }

    fn insert(&self, parent: NodeId, before: Option<NodeId>, child: NodeOrText<Id>) {
        let mut doc = self.doc.borrow_mut();
        let id = match child {
            NodeOrText::AppendNode(node) => node.id,
            NodeOrText::AppendText(text) => {
                let tag = if matches!(doc.nodes[parent.0].tag.as_str(), "style" | "script") {
                    "#cdata-section"
                } else {
                    "#text"
                };
                let previous = match before {
                    Some(n) => doc.nodes[n.0].prev,
                    None => doc.nodes[parent.0].last,
                };
                if let Some(previous) = previous
                    && doc.nodes[previous.0].tag == tag
                {
                    doc.nodes[previous.0].text.push_str(&text);
                    return;
                }
                doc.push(Node::text(tag, text.to_string()))
            }
        };
        doc.insert(parent, before, id);
    }
}

fn attributes(attrs: Vec<Attribute>) -> impl Iterator<Item = (String, String)> {
    attrs.into_iter().map(|a| {
        let local: &str = &a.name.local;
        let name = a
            .name
            .prefix
            .map_or_else(|| local.to_owned(), |prefix| format!("{prefix}:{local}"));
        (name, a.value.to_string())
    })
}

impl TreeSink for Arena {
    type Handle = Id;
    type Output = Document;
    type ElemName<'a> = &'a QualName;

    fn finish(self) -> Document {
        self.doc.into_inner()
    }
    fn parse_error(&self, _: Cow<'static, str>) {}
    fn get_document(&self) -> Id {
        Rc::new(Handle {
            id: Document::ROOT,
            name: pseudo(),
            math: false,
        })
    }
    fn elem_name<'a>(&'a self, target: &'a Id) -> &'a QualName {
        &target.name
    }

    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, flags: ElementFlags) -> Id {
        let tag = self
            .restore_name
            .borrow()
            .as_ref()
            .filter(|(alias, _)| alias == &name.local)
            .map_or_else(|| name.local.to_string(), |(_, original)| original.to_string());
        let mut node = Node::new(tag);
        node.attrs.extend(attributes(attrs));
        node.implicit = self.start.borrow().as_ref() != Some(&name.local);
        self.add(node, name, flags.mathml_annotation_xml_integration_point)
    }

    fn create_comment(&self, content: StrTendril) -> Id {
        let node = if self.pi.get() {
            let (target, data) = split_pi(&content);
            Node::pi(target, data)
        } else {
            Node::text("#comment", content.as_ref())
        };
        self.add(node, pseudo(), false)
    }

    fn create_pi(&self, target: StrTendril, data: StrTendril) -> Id {
        self.add(Node::pi(target.as_ref(), data.as_ref()), pseudo(), false)
    }

    fn append(&self, parent: &Id, child: NodeOrText<Id>) {
        self.insert(parent.id, None, child);
    }

    fn append_based_on_parent_node(&self, element: &Id, previous: &Id, child: NodeOrText<Id>) {
        let parent = self.doc.borrow().nodes[element.id.0].parent;
        if let Some(parent) = parent {
            if matches!(child, NodeOrText::AppendText(_)) {
                // Keep direct foster-parented text with the table so the opt-in
                // table pre-converter can discard it, as it does under libxml.
                self.insert(element.id, None, child);
            } else {
                self.insert(parent, Some(element.id), child);
            }
        } else {
            self.append(previous, child);
        }
    }

    fn append_doctype_to_document(&self, name: StrTendril, public: StrTendril, system: StrTendril) {
        let suffix = if !public.is_empty() {
            if system.is_empty() {
                format!(" PUBLIC \"{public}\"")
            } else {
                format!(" PUBLIC \"{public}\" \"{system}\"")
            }
        } else if !system.is_empty() {
            format!(" SYSTEM \"{system}\"")
        } else {
            String::new()
        };
        self.doc.borrow_mut().doctype = Some(format!("<!DOCTYPE {name}{suffix}>"));
    }
    // A template's inert contents are represented as children for conversion.
    fn get_template_contents(&self, target: &Id) -> Id {
        target.clone()
    }
    fn same_node(&self, a: &Id, b: &Id) -> bool {
        a.id == b.id
    }
    fn set_quirks_mode(&self, _: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &Id, child: NodeOrText<Id>) {
        let parent = self.doc.borrow().nodes[sibling.id.0].parent;
        if let Some(parent) = parent {
            self.insert(parent, Some(sibling.id), child);
        }
    }

    fn add_attrs_if_missing(&self, target: &Id, attrs: Vec<Attribute>) {
        let mut doc = self.doc.borrow_mut();
        let dest = &mut doc.nodes[target.id.0].attrs;
        let mut index = self.attr_names.borrow_mut();
        let seen = index
            .entry(target.id)
            .or_insert_with(|| dest.iter().map(|(name, _)| name.clone()).collect());
        for (key, value) in attributes(attrs) {
            #[cfg(test)]
            self.attr_merge_checks.set(self.attr_merge_checks.get() + 1);
            if seen.insert(key.clone()) {
                dest.push((key, value));
            }
        }
    }

    fn remove_from_parent(&self, target: &Id) {
        self.doc.borrow_mut().detach(target.id);
    }

    fn reparent_children(&self, target: &Id, parent: &Id) {
        if target.id == parent.id {
            return;
        }
        let mut doc = self.doc.borrow_mut();
        while let Some(child) = doc.nodes[target.id.0].first {
            doc.insert(parent.id, None, child);
        }
    }

    fn is_mathml_annotation_xml_integration_point(&self, node: &Id) -> bool {
        node.math
    }
    fn allow_declarative_shadow_roots(&self, _: &Id) -> bool {
        false
    }
}

// Inspect tokens before the HTML5 tree builder repairs them. Reuse the
// tokenizer's actual raw-text states rather than scanning strings for tags.
struct Source {
    tree: TreeBuilder<Id, Arena>,
    after_pre: Cell<bool>,
    table: RefCell<TableSource>,
    bogus_pi: Cell<bool>,
    code_depth: Cell<usize>,
    orphan_li: Cell<usize>,
}

#[derive(Default)]
struct TableSource {
    // Track structural nesting, including non-table direct children.
    stack: Vec<LocalName>,
    table_depth: usize,
    malformed: bool,
    comments: bool,
}

fn table_container(tag: &str) -> bool {
    matches!(tag, "table" | "thead" | "tbody" | "tfoot" | "tr")
}

fn void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

impl TableSource {
    fn close(&mut self, tag: &str) {
        // Never scan an unbounded run of inline nodes for every mismatched end
        // tag. The table precheck only needs the nearest structure.
        if let Some(index) = self.stack.iter().rev().take(512).position(|name| &**name == tag) {
            let from = self.stack.len() - index - 1;
            self.table_depth -= self.stack[from..].iter().filter(|n| &***n == "table").count();
            self.stack.truncate(from);
        }
    }

    fn start(&mut self, tag: &LocalName) {
        let t = tag.as_ref();
        if self.table_depth == 0 && t != "table" {
            self.malformed |= table_tag(t);
            return;
        }

        // HTML permits omitted end tags at these boundaries.
        if table_tag(t) && t != "table" {
            if matches!(t, "td" | "th" | "tr" | "thead" | "tbody" | "tfoot")
                && let Some(cell) = self
                    .stack
                    .last()
                    .filter(|s| matches!(s.as_ref(), "td" | "th"))
                    .cloned()
            {
                self.close(cell.as_ref());
            }
            if matches!(t, "tr" | "thead" | "tbody" | "tfoot")
                && self.stack.last().is_some_and(|s| &**s == "tr")
            {
                self.close("tr");
            }
            if matches!(t, "thead" | "tbody" | "tfoot")
                && let Some(section) = self
                    .stack
                    .last()
                    .filter(|s| matches!(s.as_ref(), "thead" | "tbody" | "tfoot"))
                    .cloned()
            {
                self.close(section.as_ref());
            }
        }
        let p = self.stack.last().map_or("", AsRef::as_ref);
        self.malformed |= match p {
            "table" => !matches!(t, "caption" | "colgroup" | "thead" | "tbody" | "tfoot" | "tr"),
            "thead" | "tbody" | "tfoot" => t != "tr",
            "tr" => !matches!(t, "td" | "th"),
            _ => false,
        };
        self.malformed |= match t {
            "table" => self.table_depth != 0,
            "td" | "th" => p != "tr",
            "caption" | "colgroup" | "thead" | "tbody" | "tfoot" => p != "table",
            _ => false,
        };
        if !void_tag(t) {
            self.stack.push(tag.clone());
            self.table_depth += usize::from(t == "table");
        }
    }
}

fn compatibility_tag(name: &str) -> LocalName {
    // NUL cannot occur in an HTML tag name supplied by the tokenizer.
    // The alias is only used to route through HTML5's generic tag handling.
    LocalName::from(format!("compat\0{name}"))
}

impl TokenSink for Source {
    type Handle = Id;
    fn process_token(&self, mut token: Token, line: u64) -> TokenSinkResult<Id> {
        if let Token::ParseError(error) = &token {
            if error == "Saw ? in state TagOpen" {
                self.bogus_pi.set(true);
            }
            return TokenSinkResult::Continue;
        }
        let arena = &self.tree.sink;
        let mut table = self.table.borrow_mut();
        arena.pi.set(false);
        let bogus_pi = self.bogus_pi.replace(false);
        *arena.restore_name.borrow_mut() = None;
        let mut start = None;
        let restore = self.after_pre.replace(false);
        let mut meaningful = false;
        match &mut token {
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => {
                let name: &str = &tag.name;
                self.after_pre.set(name == "pre");
                arena.body_seen.set(arena.body_seen.get() || name == "body");
                if name == "code" {
                    self.code_depth.set(self.code_depth.get() + 1);
                }
                let orphan_table_part = table.table_depth == 0 && name != "table" && table_tag(name);
                let li_in_code = name == "li" && self.code_depth.get() != 0;
                table.start(&tag.name);
                let orphan_col = orphan_table_part && name == "col";
                if orphan_table_part || li_in_code {
                    if li_in_code {
                        self.orphan_li.set(self.orphan_li.get() + 1);
                    }
                    let original = tag.name.clone();
                    tag.name = compatibility_tag(name);
                    *arena.restore_name.borrow_mut() = Some((tag.name.clone(), original));
                }
                start = Some(tag.name.clone());
                meaningful = true;
                if orphan_col {
                    // Unknown HTML tag names are not void for the tree builder.
                    let result = self.tree.process_token(Token::TagToken(tag.clone()), line);
                    if matches!(result, TokenSinkResult::Continue) {
                        tag.kind = TagKind::EndTag;
                        tag.attrs.clear();
                    }
                }
            }
            Token::TagToken(tag) => {
                let name: &str = &tag.name;
                if name == "code" {
                    self.code_depth.set(self.code_depth.get().saturating_sub(1));
                }
                let orphan_li_end = name == "li" && self.orphan_li.get() != 0;
                if orphan_li_end {
                    self.orphan_li.set(self.orphan_li.get() - 1);
                }
                if orphan_li_end || (table.table_depth == 0 && table_tag(name) && name != "table") {
                    tag.name = compatibility_tag(name);
                } else {
                    table.close(name);
                }
            }
            Token::CharacterTokens(text) => {
                if restore && text.starts_with('\n') {
                    *text = StrTendril::from(format!("\n{text}"));
                }
                meaningful = !ascii_trim(text).is_empty();
            }
            Token::CommentToken(text) => {
                // Older libxml treats processing instructions as their own nodes.
                // HTML5 exposes these as bogus comments with the leading '?'.
                let pi = bogus_pi && text.starts_with('?');
                arena.pi.set(pi);
                if table.stack.last().is_some_and(|t| table_container(t.as_ref())) {
                    table.malformed |= pi;
                    table.comments = true;
                }
            }
            _ => {}
        }
        if meaningful {
            arena.doc.borrow_mut().has_content = true;
        }
        *arena.start.borrow_mut() = start;
        drop(table);
        self.tree.process_token(token, line)
    }

    fn end(&self) {
        self.tree.end();
    }
    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.tree
            .adjusted_current_node_present_but_not_in_html_namespace()
    }
}

fn split_pi(raw: &str) -> (&str, &str) {
    let body = raw.strip_prefix('?').unwrap_or(raw);
    if let Some(pos) = body.find(|c: char| c.is_ascii_whitespace()) {
        let target = &body[..pos];
        let data = body[pos..].trim_start_matches(|c: char| c.is_ascii_whitespace());
        (target, data)
    } else if let Some(target) = body.strip_suffix('?') {
        (target, "?")
    } else {
        (body, "")
    }
}

pub(crate) fn parse(html: &str, depth: usize) -> Result<Document, HtmlToMarkdownError> {
    let sink = Arena {
        doc: RefCell::new(Document::new()),
        start: RefCell::default(),
        body_seen: Cell::new(false),
        restore_name: RefCell::default(),
        pi: Cell::new(false),
        attr_names: RefCell::default(),
        #[cfg(test)]
        attr_merge_checks: Cell::new(0),
    };
    let builder = TreeBuilder::new(
        sink,
        TreeBuilderOpts {
            scripting_enabled: false,
            ..TreeBuilderOpts::default()
        },
    );
    let tokenizer = Tokenizer::new(
        Source {
            tree: builder,
            after_pre: Cell::new(false),
            table: RefCell::default(),
            bogus_pi: Cell::new(false),
            code_depth: Cell::new(0),
            orphan_li: Cell::new(0),
        },
        TokenizerOpts::default(),
    );
    let buffer = BufferQueue::default();
    buffer.push_back(html.into());
    while !matches!(tokenizer.feed(&buffer), TokenizerResult::Done) {}
    tokenizer.end();

    let source = tokenizer.sink;
    let table = source.table.into_inner();
    let body_seen = source.tree.sink.body_seen.get();
    let mut doc = source.tree.sink.finish();
    doc.verify_depth(depth)?;
    doc.malformed_table = table.malformed;
    doc.malformed_table_with_comments = table.comments;
    restore_structure(&mut doc, body_seen);
    Ok(doc)
}

fn restore_structure(doc: &mut Document, body_seen: bool) {
    // Libxml does not synthesize tbody/colgroup or an empty head. Their DOM
    // positions otherwise change raw HTML output and sibling lookups.
    for index in 1..doc.nodes.len() {
        let node = &doc.nodes[index];
        let id = NodeId(index);
        if node.implicit && matches!(node.tag.as_str(), "tbody" | "colgroup") {
            if let Some(parent) = node.parent {
                while let Some(child) = doc.nodes[index].first {
                    doc.insert(parent, Some(id), child);
                }
                doc.detach(id);
            }
        } else if node.implicit
            && node.first.is_none()
            && node.attrs.is_empty()
            && (node.tag == "head" || (node.tag == "body" && !body_seen))
        {
            doc.detach(id);
        }
    }

    let html = doc
        .ids(Document::ROOT)
        .find(|id| !doc.nodes[id.0].is_pi && doc.nodes[id.0].tag == "html");
    let Some(body) = html.and_then(|html| {
        doc.ids(html)
            .find(|id| !doc.nodes[id.0].is_pi && doc.nodes[id.0].tag == "body")
    }) else {
        return;
    };
    let misplaced: Vec<_> = doc
        .ids(Document::ROOT)
        .filter(|id| {
            let node = &doc.nodes[id.0];
            node.tag == "#comment" || (node.is_pi && node.tag != "xml")
        })
        .collect();
    let before = doc.nodes[body.0].first;
    for id in misplaced {
        doc.insert(body, before, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_root_attribute_merges_stay_linear_in_attribute_count() -> Result<(), HtmlToMarkdownError> {
        fn merge_checks_for(tags: usize) -> Result<(usize, usize), HtmlToMarkdownError> {
            let mut html = String::from("<!DOCTYPE html>");
            for i in 0..tags {
                html.push_str(&format!("<html a{i}=\"v{i}\" dup=\"first\">"));
            }
            html.push_str("<p>Oak</p></html>");
            let sink = Arena {
                doc: RefCell::new(Document::new()),
                start: RefCell::default(),
                body_seen: Cell::new(false),
                restore_name: RefCell::default(),
                pi: Cell::new(false),
                attr_names: RefCell::default(),
                attr_merge_checks: Cell::new(0),
            };
            let builder = TreeBuilder::new(
                sink,
                TreeBuilderOpts {
                    scripting_enabled: false,
                    ..TreeBuilderOpts::default()
                },
            );
            let tokenizer = Tokenizer::new(
                Source {
                    tree: builder,
                    after_pre: Cell::new(false),
                    table: RefCell::default(),
                    bogus_pi: Cell::new(false),
                    code_depth: Cell::new(0),
                    orphan_li: Cell::new(0),
                },
                TokenizerOpts::default(),
            );
            let buffer = BufferQueue::default();
            buffer.push_back(html.as_str().into());
            while !matches!(tokenizer.feed(&buffer), TokenizerResult::Done) {}
            tokenizer.end();
            let checks = tokenizer.sink.tree.sink.attr_merge_checks.get();
            let doc = tokenizer.sink.tree.sink.finish();
            let root_html = doc
                .ids(Document::ROOT)
                .find(|id| !doc.nodes[id.0].is_pi && doc.nodes[id.0].tag == "html")
                .ok_or(HtmlToMarkdownError::InvalidHtml)?;
            Ok((checks, doc.nodes[root_html.0].attrs.len()))
        }

        let (checks_small, attrs_small) = merge_checks_for(200)?;
        let (checks_large, attrs_large) = merge_checks_for(2000)?;
        assert_eq!(attrs_small, 201);
        assert_eq!(attrs_large, 2001);
        // Each subsequent start tag carries 2 attributes, so O(1) indexed checks scale strictly linearly (10x, never 100x).
        assert_eq!(checks_small, 199 * 2);
        assert_eq!(checks_large, 1999 * 2);
        Ok(())
    }
}
