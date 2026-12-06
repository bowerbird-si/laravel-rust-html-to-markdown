use crate::{
    HtmlToMarkdownError,
    syntax::{ascii_trim, escape_xml, table_tag},
};
use std::cell::Cell;

/// Stable index into a single conversion's document arena.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(pub(crate) usize);

#[derive(Clone, Copy, Default)]
struct Prefix {
    position: usize,
    slashes: usize,
    last: Option<u8>,
}

pub(crate) struct Node {
    pub(crate) tag: String,
    pub(crate) text: String,
    pub(crate) attrs: Vec<(String, String)>,
    pub(crate) parent: Option<NodeId>,
    pub(crate) first: Option<NodeId>,
    pub(crate) last: Option<NodeId>,
    pub(crate) prev: Option<NodeId>,
    pub(crate) next: Option<NodeId>,
    pub(crate) implicit: bool,
    pub(crate) is_pi: bool,
    prefix: Cell<Option<(usize, Prefix)>>,
    revision: usize,
}

impl Node {
    pub(crate) fn new(tag: impl Into<String>) -> Self {
        Self {
            tag: tag.into(),
            text: String::new(),
            attrs: Vec::new(),
            implicit: false,
            is_pi: false,
            parent: None,
            first: None,
            last: None,
            prev: None,
            next: None,
            prefix: Cell::new(None),
            revision: 0,
        }
    }

    pub(crate) fn text(tag: &str, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::new(tag)
        }
    }

    pub(crate) fn pi(target: impl Into<String>, data: impl Into<String>) -> Self {
        Self {
            tag: target.into(),
            text: data.into(),
            is_pi: true,
            ..Self::new("")
        }
    }

    fn counted(&self) -> bool {
        self.tag != "#text" || !ascii_trim(&self.text).is_empty()
    }
}

/// Arena-backed HTML document with stable node identities and linked siblings.
///
/// ```
/// use laravel_rust_html_to_markdown_core::Document;
/// let document = Document::parse("<p>Oak</p>")?;
/// let p = document.root().next().and_then(|html| html.next()).and_then(|body| body.next());
/// assert_eq!(p.map(|p| p.value()).as_deref(), Some("Oak"));
/// # Ok::<(), laravel_rust_html_to_markdown_core::HtmlToMarkdownError>(())
/// ```
pub struct Document {
    pub(crate) nodes: Vec<Node>,
    pub(crate) malformed_table: bool,
    pub(crate) malformed_table_with_comments: bool,
    pub(crate) has_content: bool,
    pub(crate) doctype: Option<String>,
}

impl Document {
    pub(crate) const ROOT: NodeId = NodeId(0);

    pub(crate) fn new() -> Self {
        Self {
            nodes: vec![Node::new("#document")],
            malformed_table: false,
            malformed_table_with_comments: false,
            has_content: false,
            doctype: None,
        }
    }

    /// Parse HTML with the default depth limit.
    pub fn parse(html: &str) -> Result<Self, HtmlToMarkdownError> {
        crate::parser::parse(html, 512)
    }

    /// The PHP DOM document node (parent of the HTML element).
    pub fn root(&self) -> Element<'_> {
        self.element(Self::ROOT)
    }

    /// Get a read view for a handle from this document.
    pub fn get(&self, id: NodeId) -> Option<Element<'_>> {
        (id.0 < self.nodes.len()).then(|| self.element(id))
    }

    pub(crate) fn element(&self, id: NodeId) -> Element<'_> {
        Element {
            doc: self,
            id,
            captured_prev: self.nodes[id.0].prev,
        }
    }

    pub(crate) fn push(&mut self, node: Node) -> NodeId {
        let id = NodeId(self.nodes.len());
        self.nodes.push(node);
        id
    }

    pub(crate) fn ids(&self, parent: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.nodes[parent.0].first, |n| self.nodes[n.0].next)
    }

    pub(crate) fn detach(&mut self, id: NodeId) {
        let node = &self.nodes[id.0];
        let Some(parent) = node.parent else { return };
        let (prev, next) = (node.prev, node.next);
        if let Some(prev) = prev {
            self.nodes[prev.0].next = next;
        } else {
            self.nodes[parent.0].first = next;
        }
        if let Some(next) = next {
            self.nodes[next.0].prev = prev;
        } else {
            self.nodes[parent.0].last = prev;
        }
        let node = &mut self.nodes[id.0];
        (node.parent, node.prev, node.next) = (None, None, None);
        node.prefix.set(None);
    }

    pub(crate) fn insert(&mut self, parent: NodeId, before: Option<NodeId>, id: NodeId) {
        if before == Some(id) {
            return;
        }
        self.detach(id);
        let prev = match before {
            Some(next) => self.nodes[next.0].prev,
            None => self.nodes[parent.0].last,
        };
        let node = &mut self.nodes[id.0];
        (node.parent, node.prev, node.next) = (Some(parent), prev, before);
        if let Some(prev) = prev {
            self.nodes[prev.0].next = Some(id);
        } else {
            self.nodes[parent.0].first = Some(id);
        }
        if let Some(next) = before {
            self.nodes[next.0].prev = Some(id);
        } else {
            self.nodes[parent.0].last = Some(id);
        }
    }

    pub(crate) fn replace(&mut self, id: NodeId, markdown: String) -> Option<NodeId> {
        let parent = self.nodes[id.0].parent?;
        let next = self.push(Node::text("#text", markdown));
        self.insert(parent, Some(id), next);
        self.detach(id);
        Some(next)
    }

    /// Reclaims string and attribute buffers for a detached subtree iteratively.
    pub(crate) fn reclaim_if_detached(&mut self, root: NodeId) {
        if self.nodes[root.0].parent.is_some() {
            return;
        }
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let node = &mut self.nodes[id.0];
            node.text = String::new();
            node.attrs = Vec::new();
            let mut child = node.first.take();
            node.last = None;
            while let Some(child_id) = child {
                let next = self.nodes[child_id.0].next.take();
                self.nodes[child_id.0].parent = None;
                self.nodes[child_id.0].prev = None;
                stack.push(child_id);
                child = next;
            }
        }
    }

    pub(crate) fn verify_depth(&self, limit: usize) -> Result<(), HtmlToMarkdownError> {
        let mut stack = vec![(Self::ROOT, 0)];
        while let Some((id, depth)) = stack.pop() {
            if depth > limit {
                return Err(HtmlToMarkdownError::DepthLimit { limit });
            }
            stack.extend(self.ids(id).map(|child| (child, depth + 1)));
        }
        Ok(())
    }

    fn bump_revision(&mut self, parent: Option<NodeId>) {
        if let Some(parent) = parent {
            self.nodes[parent.0].revision += 1;
        }
    }

    // Only text nodes are settled. A pre-converter that edits siblings invalidates
    // this parent's cached prefix, without invalidating unrelated lists.
    fn preceding_prefix(&self, id: NodeId) -> Prefix {
        let node = &self.nodes[id.0];
        let revision = node.parent.map_or(0, |p| self.nodes[p.0].revision);
        let mut pending = Vec::new();
        let mut prefix = Prefix::default();
        let mut current = node.prev;
        while let Some(id) = current {
            let node = &self.nodes[id.0];
            if let Some((_, cached)) = node.prefix.get().filter(|(r, _)| *r == revision) {
                prefix = cached;
                break;
            }
            pending.push(id);
            current = node.prev;
        }

        let mut settled = true;
        for id in pending.into_iter().rev() {
            let node = &self.nodes[id.0];
            prefix.position += usize::from(node.counted());
            if node.tag == "#text" {
                let tail = node.text.trim_end_matches('\\');
                let slashes = node.text.len() - tail.len();
                if let Some(&last) = tail.as_bytes().last() {
                    prefix.last = Some(last);
                    prefix.slashes = slashes;
                } else {
                    prefix.slashes += slashes;
                }
                if settled {
                    node.prefix.set(Some((revision, prefix)));
                }
            } else {
                settled = false;
            }
        }
        prefix
    }
}

/// Read-only counterpart of League's `ElementInterface`.
///
/// ```
/// use laravel_rust_html_to_markdown_core::Document;
/// let doc = Document::parse("<p title=''>Oak</p>")?;
/// let p = doc.root().next().and_then(|e| e.next()).and_then(|e| e.next());
/// assert_eq!(p.and_then(|e| e.attribute("title")), Some(""));
/// # Ok::<(), laravel_rust_html_to_markdown_core::HtmlToMarkdownError>(())
/// ```
#[derive(Clone, Copy)]
pub struct Element<'a> {
    pub(crate) doc: &'a Document,
    pub(crate) id: NodeId,
    pub(crate) captured_prev: Option<NodeId>,
}

impl<'a> Element<'a> {
    fn data(&self) -> &'a Node {
        &self.doc.nodes[self.id.0]
    }

    /// Stable DOM identity for this element.
    pub fn node_id(&self) -> NodeId {
        self.id
    }

    /// PHP's `getTagName`, including pseudo-tags such as `#text`.
    pub fn tag_name(&self) -> &'a str {
        &self.data().tag
    }

    /// PHP's `getAttribute`, with missing attributes represented distinctly.
    pub fn attribute(&self, name: &str) -> Option<&'a str> {
        self.attributes()
            .find_map(|(key, value)| (key == name).then_some(value))
    }

    /// PHP's `getAttribute` convention of returning an empty string when absent.
    pub fn attribute_or_empty(&self, name: &str) -> &'a str {
        self.attribute(name).unwrap_or_default()
    }

    /// PHP's `hasAttributes`.
    pub fn has_attributes(&self) -> bool {
        !self.data().attrs.is_empty()
    }

    /// Iterate over the node's attribute names and decoded values.
    pub fn attributes(&self) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.data()
            .attrs
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }

    pub(crate) fn is_pi(&self) -> bool {
        self.data().is_pi
    }

    /// PHP's `getValue`, concatenating descendant text without tags or comments.
    pub fn value(&self) -> String {
        if self.is_pi() || (self.tag_name().starts_with('#') && self.tag_name() != "#document") {
            return self.data().text.clone();
        }
        let mut result = String::new();
        let mut cursor = self.data().first;
        while let Some(id) = cursor {
            let node = &self.doc.nodes[id.0];
            if matches!(node.tag.as_str(), "#text" | "#cdata-section") {
                result.push_str(&node.text);
            }
            cursor = node.first.or_else(|| self.after_subtree(id));
        }
        result
    }

    fn after_subtree(&self, mut id: NodeId) -> Option<NodeId> {
        while id != self.id {
            let node = &self.doc.nodes[id.0];
            if node.next.is_some() {
                return node.next;
            }
            id = node.parent?;
        }
        None
    }

    /// PHP's `getChildrenAsString`: canonical XML for this whole node,
    /// including opening and closing tags, sorted attributes, and no comments.
    pub fn children_as_string(&self) -> String {
        self.serialize(&[])
    }

    pub(crate) fn serialize(&self, omit: &[&str]) -> String {
        let mut out = String::new();
        let mut frames = vec![(*self, false)];
        while let Some((node, closing)) = frames.pop() {
            let tag = node.tag_name();
            if node.is_pi() {
                out.push_str("<?");
                out.push_str(tag);
                if !node.data().text.is_empty() {
                    out.push(' ');
                    out.push_str(&node.data().text);
                }
                out.push_str("?>");
                if node.id == self.id {
                    out.push('\n');
                }
                continue;
            }
            match tag {
                "#text" | "#cdata-section" => escape_xml(&node.data().text, false, &mut out),
                "#comment" => {}
                _ if closing => {
                    out.push_str("</");
                    out.push_str(tag);
                    out.push('>');
                }
                _ => {
                    if tag != "#document" && !omit.contains(&tag) {
                        out.push_str(&node.opening());
                        frames.push((node, true));
                    }
                    frames.extend(node.children_rev().map(|e| (e, false)));
                }
            }
        }
        out
    }

    pub(crate) fn opening(&self) -> String {
        let mut out = format!("<{}", self.tag_name());
        let mut attrs: Vec<_> = self.attributes().collect();
        attrs.sort_unstable_by_key(|(name, _)| *name);
        for (name, value) in attrs {
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            escape_xml(value, true, &mut out);
            out.push('"');
        }
        out.push('>');
        out
    }

    /// PHP's `getParent`.
    pub fn parent(&self) -> Option<Self> {
        self.data().parent.map(|p| self.doc.element(p))
    }
    /// PHP's `hasParent`.
    pub fn has_parent(&self) -> bool {
        self.data().parent.is_some()
    }
    /// PHP's `getChildren`, in document order.
    pub fn children(&self) -> Vec<Self> {
        self.child_iter().collect()
    }
    /// PHP's `hasChildren`.
    pub fn has_children(&self) -> bool {
        self.data().first.is_some()
    }
    /// PHP's `getNextSibling`, using the live tree.
    pub fn next_sibling(&self) -> Option<Self> {
        self.data().next.map(|n| self.doc.element(n))
    }
    /// PHP's `getPreviousSibling`, captured when this view was created.
    pub fn previous_sibling(&self) -> Option<Self> {
        self.captured_prev.map(|p| self.doc.element(p))
    }
    /// PHP's `getNext`: first child, next sibling, or the next ancestor's sibling.
    pub fn next(&self) -> Option<Self> {
        self.first_child()
            .or_else(|| std::iter::successors(Some(*self), Self::parent).find_map(|n| n.next_sibling()))
    }

    /// PHP's `isText`.
    pub fn is_text(&self) -> bool {
        self.tag_name() == "#text"
    }

    /// PHP's `isBlock` (a narrower set than HTML's block tags).
    pub fn is_block(&self) -> bool {
        matches!(
            self.tag_name(),
            "blockquote"
                | "body"
                | "div"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "h5"
                | "h6"
                | "hr"
                | "html"
                | "li"
                | "p"
                | "ol"
                | "ul"
        )
    }

    /// PHP's `isWhitespace`, true only for text nodes with no non-whitespace content.
    pub fn is_whitespace(&self) -> bool {
        !self.data().counted()
    }

    /// PHP's `isDescendantOf`, testing ancestors only.
    pub fn is_descendant_of(&self, tags: &[&str]) -> bool {
        self.ancestors().any(|e| tags.contains(&e.tag_name()))
    }

    /// PHP's `getSiblingPosition`, counting non-whitespace siblings and returning zero when detached.
    pub fn sibling_position(&self) -> usize {
        if self.has_parent() {
            self.doc.preceding_prefix(self.id).position + usize::from(!self.is_whitespace())
        } else {
            0
        }
    }

    /// PHP's `equals`, comparing node identity, not contents.
    pub fn equals(&self, other: &Self) -> bool {
        std::ptr::eq(self.doc, other.doc) && self.id == other.id
    }

    /// PHP's `getListItemLevel`, counting ancestor list items.
    pub fn list_item_level(&self) -> usize {
        self.ancestors().filter(|e| e.tag_name() == "li").count()
    }

    pub(crate) fn first_child(&self) -> Option<Self> {
        self.data().first.map(|id| self.doc.element(id))
    }

    pub(crate) fn ancestors(&self) -> impl Iterator<Item = Self> {
        std::iter::successors(self.parent(), Self::parent)
    }

    pub(crate) fn child_iter(&self) -> impl Iterator<Item = Self> + '_ {
        std::iter::successors(self.first_child(), Self::next_sibling)
    }

    fn children_rev(&self) -> impl Iterator<Item = Self> {
        std::iter::successors(
            self.data().last.map(|id| self.doc.element(id)),
            Self::live_previous,
        )
    }

    fn live_previous(&self) -> Option<Self> {
        self.data().prev.map(|id| self.doc.element(id))
    }

    pub(crate) fn previous_text(&self) -> impl Iterator<Item = &'a str> {
        std::iter::successors(self.live_previous(), Self::live_previous)
            .filter(|e| e.is_text())
            .map(|e| e.data().text.as_str())
    }

    pub(crate) fn preceding_escape(&self) -> (usize, Option<u8>) {
        let mut slashes = 0;
        for node in std::iter::successors(Some(*self), Self::parent) {
            let prefix = self.doc.preceding_prefix(node.id);
            slashes += prefix.slashes;
            if prefix.last.is_some() {
                return (slashes, prefix.last);
            }
        }
        (slashes, None)
    }

    pub(crate) fn table_id(&self) -> Option<NodeId> {
        self.ancestors().find(|e| e.tag_name() == "table").map(|e| e.id)
    }

    pub(crate) fn inside_table(&self) -> bool {
        self.ancestors().any(|e| table_tag(e.tag_name()))
    }
}

/// Mutable view passed to PHP-style `PreConverter` hooks.
///
/// For example, walk [Self::snapshot_children] and use [Self::replace_text]
/// to clear direct text nodes without changing their siblings' identities.
pub struct ElementMut<'a> {
    pub(crate) doc: &'a mut Document,
    pub(crate) id: NodeId,
    pub(crate) captured_prev: Option<NodeId>,
}

impl ElementMut<'_> {
    /// Stable identity of the node being pre-converted.
    pub fn node_id(&self) -> NodeId {
        self.id
    }

    /// Borrow the PHP-style read view of the current node.
    pub fn as_element(&self) -> Element<'_> {
        Element {
            doc: self.doc,
            id: self.id,
            captured_prev: self.captured_prev,
        }
    }

    /// Borrow any node from this document by handle.
    pub fn get(&self, id: NodeId) -> Option<Element<'_>> {
        self.doc.get(id)
    }

    /// Snapshot direct children without borrowing the arena for the iteration.
    pub fn snapshot_children(&self) -> Vec<NodeId> {
        self.doc.ids(self.id).collect()
    }

    /// Live next-sibling handle, if any.
    pub fn next_sibling_id(&self) -> Option<NodeId> {
        self.doc.nodes[self.id.0].next
    }

    /// Append the source's children in order, leaving the source empty.
    pub fn reparent_children_from(&mut self, source: NodeId) {
        if source == self.id || self.doc.get(source).is_none() {
            return;
        }
        let ids: Vec<_> = self.doc.ids(source).collect();
        for id in ids {
            self.reparent_node_into(id, self.id);
        }
    }

    /// Move a node to the end of another node's children. Ignore moves that would create a cycle.
    pub fn reparent_node_into(&mut self, node: NodeId, new_parent: NodeId) {
        if node == Document::ROOT || self.doc.get(node).is_none() {
            return;
        }
        let Some(parent) = self.doc.get(new_parent) else {
            return;
        };
        if parent.tag_name().starts_with('#')
            || node == new_parent
            || parent.ancestors().any(|p| p.id == node)
        {
            return;
        }
        self.doc.bump_revision(self.doc.nodes[node.0].parent);
        self.doc.insert(new_parent, None, node);
    }

    /// Unlink a node without changing its handle.
    pub fn detach(&mut self, node: NodeId) {
        if let Some(n) = self.doc.nodes.get(node.0) {
            self.doc.bump_revision(n.parent);
            self.doc.detach(node);
        }
    }

    /// Replace a node with a fresh text node, as PHP's `setFinalMarkdown` does.
    pub fn replace_text(&mut self, node: NodeId, text: &str) {
        if let Some(n) = self.doc.nodes.get(node.0) {
            self.doc.bump_revision(n.parent);
            self.doc.replace(node, text.to_owned());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sibling_position_changes_after_replacement_and_detachment() -> Result<(), HtmlToMarkdownError> {
        let mut doc = Document::parse("<ol> <li>a</li> x <li>b</li><!-- c --><li>c</li> </ol>")?;
        let Some(list) =
            std::iter::successors(Some(doc.root()), Element::next).find(|n| n.tag_name() == "ol")
        else {
            return Err(HtmlToMarkdownError::InvalidHtml);
        };
        let list = list.id;
        let ids: Vec<_> = doc.ids(list).collect();
        let wanted = [0, 1, 2, 3, 4, 5, 5];
        assert_eq!(ids.len(), wanted.len());
        for index in [6, 3, 6, 0, 1, 5, 2, 4, 0, 6] {
            assert_eq!(doc.element(ids[index]).sibling_position(), wanted[index]);
        }
        let mut edit = ElementMut {
            doc: &mut doc,
            id: list,
            captured_prev: None,
        };
        edit.replace_text(ids[1], "");
        assert_eq!(edit.doc.element(ids[1]).sibling_position(), 0);
        assert_eq!(edit.doc.element(ids[2]).sibling_position(), 1);
        assert_eq!(edit.doc.element(ids[3]).sibling_position(), 2);
        assert_eq!(edit.doc.element(ids[6]).sibling_position(), 4);
        edit.replace_text(ids[3], "");
        assert_eq!(edit.doc.element(ids[4]).sibling_position(), 2);
        assert_eq!(edit.doc.element(ids[6]).sibling_position(), 3);
        Ok(())
    }

    #[test]
    fn blocked_cycle_keeps_tree_intact() -> Result<(), HtmlToMarkdownError> {
        let mut doc = Document::parse("<p><b>x</b></p>")?;
        let Some(p) = std::iter::successors(Some(doc.root()), Element::next).find(|n| n.tag_name() == "p")
        else {
            return Err(HtmlToMarkdownError::InvalidHtml);
        };
        let child = p.first_child().ok_or(HtmlToMarkdownError::InvalidHtml)?.id;
        let paragraph = p.id;
        let mut edit = ElementMut {
            doc: &mut doc,
            id: paragraph,
            captured_prev: None,
        };
        edit.reparent_node_into(paragraph, child);
        assert_eq!(edit.as_element().children_as_string(), "<p><b>x</b></p>");
        Ok(())
    }
}
