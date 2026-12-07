//! A small, tolerant HTML → Markdown converter.
//!
//! Only the subset that release-note pages use is supported: headings,
//! paragraphs, lists, inline code, preformatted blocks, links, emphasis and
//! line breaks. Everything inside `script`, `style`, `nav`, `header`, `footer`,
//! `aside` and `blockquote` is dropped, so a page's navigation and its date
//! hint never leak into the notes (the adapter reads dates separately).
//!
//! The parser is deliberately forgiving: real pages are minified, attributes
//! may be unquoted, and tags may be left open. It is not a general-purpose HTML
//! engine and does not try to be one.

/// Convert the supported HTML subset to Markdown.
pub fn to_markdown(html: &str) -> String {
    let mut converter = Converter::default();
    converter.run(html);
    converter.finish()
}

/// Tags whose entire content is dropped.
const SKIP: &[&str] = &[
    "script",
    "style",
    "nav",
    "header",
    "footer",
    "aside",
    "blockquote",
    "svg",
    "form",
    "button",
    "template",
    "noscript",
];

#[derive(Default)]
struct Converter {
    out: String,
    /// The skipped element and how deeply it is nested.
    skip: Option<(String, usize)>,
    /// Depth inside `<pre>` (content is copied verbatim).
    pre: usize,
    /// Open list nesting; each level indents bullets by two spaces.
    lists: usize,
    /// Depth inside `<li>`, so a paragraph inside a bullet stays on its line.
    items: usize,
    /// `out.len()` and target at `<a href>` open, while the link text is written.
    link: Option<(usize, String)>,
    /// Depth of `<a>` elements whose content must be dropped (anchors).
    anchor_skip: usize,
    /// The next word glues to the previous character (after `` ` ``, `[`, `*`).
    attach: bool,
}

impl Converter {
    fn run(&mut self, html: &str) {
        let mut i = 0;
        while i < html.len() {
            if html.as_bytes()[i] == b'<' {
                // Only a `<` that opens a plausible tag (`<`, `</`, `<!`, `<?`, or
                // `<letter`) is markup; anything else (`x < 5`, `a<b`) is literal
                // text and must not swallow or drop the surrounding content.
                let next = html.as_bytes().get(i + 1).copied();
                let opens_tag = matches!(next, Some(b'/' | b'!' | b'?'))
                    || next.is_some_and(|byte| byte.is_ascii_alphabetic());
                match opens_tag.then(|| find_tag_end(html, i)).flatten() {
                    Some(end) => {
                        self.tag(&html[i + 1..end - 1]);
                        i = end;
                    }
                    None => {
                        self.text("<");
                        i += 1;
                    }
                }
            } else {
                let next = html[i..].find('<').map_or(html.len(), |p| i + p);
                self.text(&html[i..next]);
                i = next;
            }
        }
    }

    fn finish(mut self) -> String {
        while self.out.ends_with([' ', '\n']) {
            self.out.pop();
        }
        self.out.push('\n');
        self.out
    }

    fn tag(&mut self, raw: &str) {
        let raw = raw.trim();
        if raw.starts_with('!') || raw.is_empty() {
            return;
        }
        let closing = raw.starts_with('/');
        let mut body = raw.trim_start_matches('/');
        let self_closing = body.ends_with('/');
        body = body.trim_end_matches('/');
        let (name, attrs) = parse_tag(body);

        if let Some((skip_name, depth)) = self.skip.as_mut() {
            if name == *skip_name {
                if closing {
                    *depth -= 1;
                    if *depth == 0 {
                        self.skip = None;
                    }
                } else if !self_closing {
                    *depth += 1;
                }
            }
            return;
        }
        if SKIP.contains(&name.as_str()) {
            if !closing {
                self.skip = Some((name, 1));
            }
            return;
        }

        if closing {
            self.close(&name);
        } else {
            self.open(&name, &attrs);
        }
    }

    fn open(&mut self, name: &str, attrs: &[(String, String)]) {
        if self.anchor_skip > 0 {
            if name == "a" {
                self.anchor_skip += 1;
            }
            return;
        }
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.blank();
                let level = name[1..].parse::<usize>().unwrap_or(1);
                self.out.push_str(&"#".repeat(level));
                self.out.push(' ');
            }
            "p" => {
                if self.items == 0 {
                    self.blank();
                }
            }
            "ul" | "ol" => {
                if self.lists == 0 {
                    self.blank();
                } else {
                    self.newline();
                }
                self.lists += 1;
            }
            "li" => {
                self.newline();
                let depth = self.lists.max(1);
                self.out.push_str(&"  ".repeat(depth - 1));
                self.out.push_str("- ");
                self.items += 1;
            }
            "pre" => {
                self.blank();
                self.out.push_str("```\n");
                self.pre += 1;
            }
            "br" => self.newline(),
            "hr" => {
                self.blank();
                self.out.push_str("---");
                self.blank();
            }
            "code" if self.pre == 0 => {
                self.out.push('`');
                self.attach = true;
            }
            "strong" | "b" => {
                self.out.push_str("**");
                self.attach = true;
            }
            "em" | "i" => {
                self.out.push('*');
                self.attach = true;
            }
            "a" => {
                let class = attr(attrs, "class").unwrap_or_default();
                let href = attr(attrs, "href");
                if class
                    .split_whitespace()
                    .any(|c| c == "anchor" || c == "headerlink")
                    || href.is_none()
                    || self.pre > 0
                {
                    self.anchor_skip += 1;
                } else {
                    self.out.push('[');
                    self.attach = true;
                    self.link = Some((self.out.len(), href.unwrap_or_default()));
                }
            }
            _ => {}
        }
    }

    fn close(&mut self, name: &str) {
        if self.anchor_skip > 0 {
            if name == "a" {
                self.anchor_skip -= 1;
            }
            return;
        }
        match name {
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => self.blank(),
            "p" => {
                if self.items == 0 {
                    self.blank();
                }
            }
            "ul" | "ol" => {
                self.lists = self.lists.saturating_sub(1);
                if self.lists == 0 {
                    self.blank();
                } else {
                    self.newline();
                }
            }
            "li" => {
                self.items = self.items.saturating_sub(1);
                self.newline();
            }
            "pre" => {
                self.pre = self.pre.saturating_sub(1);
                self.newline();
                self.out.push_str("```");
                self.blank();
            }
            "code" if self.pre == 0 => self.out.push('`'),
            "strong" | "b" => self.out.push_str("**"),
            "em" | "i" => self.out.push('*'),
            "a" => {
                if let Some((start, href)) = self.link.take() {
                    if self.out.len() > start {
                        self.out.push_str("](");
                        self.out.push_str(&href);
                        self.out.push(')');
                    } else {
                        self.out.truncate(start - 1);
                    }
                }
            }
            _ => {}
        }
    }

    fn text(&mut self, text: &str) {
        if self.skip.is_some() || self.anchor_skip > 0 {
            return;
        }
        let decoded = decode_entities(text);
        if self.pre > 0 {
            self.out.push_str(&decoded);
            return;
        }
        let attach = std::mem::take(&mut self.attach);
        let mut first = true;
        for word in decoded.split_whitespace() {
            if !(first && attach)
                && !starts_with_punctuation(word)
                && !self.out.is_empty()
                && !self.out.ends_with(' ')
                && !self.out.ends_with('\n')
            {
                self.out.push(' ');
            }
            self.out.push_str(word);
            first = false;
        }
        if decoded.ends_with(char::is_whitespace)
            && !self.out.ends_with(' ')
            && !self.out.ends_with('\n')
        {
            self.out.push(' ');
        }
    }

    fn newline(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }

    fn blank(&mut self) {
        self.newline();
        if !self.out.is_empty() && !self.out.ends_with("\n\n") {
            self.out.push('\n');
        }
    }
}

/// Whether a word is punctuation that must not be pushed away from the
/// preceding token (`` `x` , `` would read wrong).
fn starts_with_punctuation(word: &str) -> bool {
    matches!(
        word.chars().next(),
        Some(',' | '.' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '\u{2019}' | '\u{201d}')
    )
}

/// Find the index just past the `>` that closes the tag starting at `start`.
fn find_tag_end(html: &str, start: usize) -> Option<usize> {
    if html[start..].starts_with("<!--") {
        return html[start..].find("-->").map(|p| start + p + 3);
    }
    let mut quote = 0u8;
    let bytes = html.as_bytes();
    for (relative, &byte) in bytes[start + 1..].iter().enumerate() {
        let offset = start + 1 + relative;
        match quote {
            0 => {
                if byte == b'"' || byte == b'\'' {
                    quote = byte;
                } else if byte == b'>' {
                    return Some(offset + 1);
                }
            }
            open => {
                if byte == open {
                    quote = 0;
                }
            }
        }
    }
    None
}

/// Split a tag body into its lowercased name and its attributes.
fn parse_tag(body: &str) -> (String, Vec<(String, String)>) {
    let bytes = body.as_bytes();
    let mut i = 0;
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let name = body[..i].to_ascii_lowercase();
    let mut attrs = Vec::new();
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let key = body[key_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let value_start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                value = body[value_start..i].to_string();
                if i < bytes.len() {
                    i += 1;
                }
            } else {
                let value_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                value = body[value_start..i].to_string();
            }
        }
        if !key.is_empty() {
            attrs.push((key, value));
        }
    }
    (name, attrs)
}

fn attr(attrs: &[(String, String)], name: &str) -> Option<String> {
    attrs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.clone())
}

/// Decode the named and numeric entities that appear in release notes.
pub fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(semi) = tail.find(';') else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..semi];
        if entity.len() > 10 {
            out.push('&');
            rest = &tail[1..];
            continue;
        }
        match resolve_entity(entity) {
            Some(text) => {
                out.push_str(&text);
                rest = &tail[semi + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn resolve_entity(entity: &str) -> Option<String> {
    if let Some(digits) = entity.strip_prefix('#') {
        let code = if let Some(hex) = digits.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok()?
        } else {
            digits.parse::<u32>().ok()?
        };
        return char::from_u32(code).map(|c| c.to_string());
    }
    let ch = match entity {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" | "thinsp" | "ensp" | "emsp" => ' ',
        "shy" => '\u{ad}',
        "rsquo" => '\u{2019}',
        "lsquo" => '\u{2018}',
        "rdquo" => '\u{201d}',
        "ldquo" => '\u{201c}',
        "mdash" => '\u{2014}',
        "ndash" => '\u{2013}',
        "hellip" => '\u{2026}',
        "copy" => '\u{a9}',
        "reg" => '\u{ae}',
        "trade" => '\u{2122}',
        "middot" => '\u{b7}',
        "times" => '\u{d7}',
        "rarr" => '\u{2192}',
        "larr" => '\u{2190}',
        "laquo" => '\u{ab}',
        "raquo" => '\u{bb}',
        _ => return None,
    };
    Some(ch.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_headings_paragraphs_and_lists() {
        let html = "<h2 id=x>Language\n<a class=anchor href=#x>#</a></h2><p>Intro text.</p>\
                    <ul><li>First <code>item</code></li><li>Second <a href=https://e.x>link</a></li></ul>";
        let md = to_markdown(html);
        assert!(md.contains("## Language"), "{md}");
        assert!(md.contains("Intro text."), "{md}");
        assert!(md.contains("- First `item`"), "{md}");
        assert!(md.contains("- Second [link](https://e.x)"), "{md}");
        assert!(!md.contains("](#x)"), "anchors are dropped: {md}");
    }

    #[test]
    fn drops_navigation_and_scripts() {
        let html = "<nav><ul><li>1.99.0</li></ul></nav><script>var a = '<h2>';</script>\
                    <main><h2>Libraries</h2><ul><li>Real</li></ul></main><footer>no</footer>";
        let md = to_markdown(html);
        assert!(md.contains("## Libraries"), "{md}");
        assert!(md.contains("- Real"), "{md}");
        assert!(!md.contains("1.99.0"), "{md}");
        assert!(!md.contains("var a"), "{md}");
        assert!(!md.contains("no"), "{md}");
    }

    #[test]
    fn keeps_preformatted_blocks_verbatim() {
        let html = "<p>Old:</p><pre><code>fn main() {\n    a &lt; b\n}\n</code></pre><p>New.</p>";
        let md = to_markdown(html);
        assert!(md.contains("```\nfn main() {\n    a < b\n}\n```"), "{md}");
        assert!(md.contains("New."), "{md}");
    }

    #[test]
    fn inline_code_keeps_surrounding_spaces() {
        let md = to_markdown(
            "<li><a href=#>Lint against <code>#[repr(..)]</code> attributes and <code>Infallible</code> is now an alias</a></li>",
        );
        assert!(md.contains("`#[repr(..)]` attributes"), "{md}");
        assert!(md.contains("`Infallible` is now an alias"), "{md}");
        let punct = to_markdown("<li><code>a</code>, <code>b</code>.</li>");
        assert!(punct.contains("`a`, `b`."), "{punct}");
    }

    #[test]
    fn paragraphs_inside_bullets_stay_on_the_line() {
        let html = "<ul class=simple><li><p>First <code>a</code> item.</p></li>\
                    <li><p>Second.</p><ul><li><p>Nested.</p></li></ul></li></ul>";
        let md = to_markdown(html);
        assert!(md.contains("- First `a` item."), "{md}");
        assert!(md.contains("- Second.\n  - Nested."), "{md}");
        assert!(!md.contains("- \n"), "no blank line after the marker: {md}");
    }

    #[test]
    fn sphinx_headerlinks_are_dropped() {
        let md = to_markdown(
            "<h2>New Modules<a class=headerlink href=#new-modules>\u{b6}</a></h2><ul><li><p>x</p></li></ul>",
        );
        assert!(md.contains("## New Modules"), "{md}");
        assert!(!md.contains('\u{b6}'), "{md}");
        assert!(!md.contains("(#new-modules)"), "{md}");
    }

    #[test]
    fn decodes_entities() {
        assert_eq!(
            decode_entities("a &amp; b &lt;c&gt; &#39;d&#x27;"),
            "a & b <c> 'd'"
        );
        assert_eq!(
            decode_entities("&rsquo;quoted&rsquo;"),
            "\u{2019}quoted\u{2019}"
        );
        assert_eq!(decode_entities("bare & sign"), "bare & sign");
        assert_eq!(decode_entities("&unknown;"), "&unknown;");
    }

    #[test]
    fn handles_unquoted_attributes_and_nesting() {
        let html = "<diiv class=content><h3 id=notes>Notes</h3><ul><li>One<ul><li>Nested</li></ul></li></ul></div>";
        let md = to_markdown(html);
        assert!(md.contains("### Notes"), "{md}");
        assert!(md.contains("- One"), "{md}");
        assert!(md.contains("  - Nested"), "{md}");
    }

    #[test]
    fn ignores_stray_lt_in_text() {
        // A bare `<` must not be treated as a tag or drop the trailing text.
        let md = to_markdown("<p>a < b and c > d</p>");
        assert!(md.contains('<'), "{md}");
        assert!(md.contains("b and c"), "{md}");
        assert!(md.contains('d'), "{md}");

        // An unterminated tag keeps its text instead of dropping the rest.
        let md = to_markdown("<p>keep <b");
        assert!(md.contains('<'), "{md}");
        assert!(md.contains('b'), "{md}");
    }
}
