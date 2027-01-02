//! Plain text from the HTML in feed entries, for the reader and search.

use scraper::{Html, Node};

/// Elements that start a new paragraph.
const BLOCKS: &[&str] = &[
    "p",
    "div",
    "br",
    "li",
    "ul",
    "ol",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "blockquote",
    "pre",
    "tr",
    "table",
    "section",
    "article",
    "header",
    "footer",
    "figure",
    "figcaption",
    "hr",
    "dd",
    "dt",
];

/// Elements whose text is never shown.
const HIDDEN: &[&str] = &["script", "style", "template", "noscript"];

/// The text of an HTML fragment: entities decoded, whitespace collapsed, and
/// block elements turned into paragraphs separated by a blank line.
#[must_use]
pub fn html_to_text(html: &str) -> String {
    let doc = Html::parse_fragment(html);
    let mut paragraphs = vec![String::new()];
    for node in doc.tree.root().descendants() {
        match node.value() {
            Node::Text(text) => {
                let hidden = node
                    .parent()
                    .and_then(|p| p.value().as_element().map(|e| HIDDEN.contains(&e.name())))
                    .unwrap_or(false);
                if let (false, Some(current)) = (hidden, paragraphs.last_mut()) {
                    current.push_str(text);
                }
            }
            Node::Element(el) if BLOCKS.contains(&el.name()) => paragraphs.push(String::new()),
            _ => {}
        }
    }
    paragraphs
        .iter()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraphs_entities_and_hidden_text() {
        let html = "<p>One &amp; <b>two</b></p>\n<script>x()</script><p>  Three\n four </p>";
        assert_eq!(html_to_text(html), "One & two\n\nThree four");
    }

    #[test]
    fn plain_text_passes_through() {
        assert_eq!(html_to_text("Just words."), "Just words.");
        assert_eq!(html_to_text(""), "");
    }
}
