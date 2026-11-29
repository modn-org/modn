//! A small bounded element tree read from untrusted FOMOD XML.

use anyhow::{anyhow, bail, Context, Result};
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

const MAX_DEPTH: usize = 64;
const MAX_ELEMENTS: usize = 50_000;

/// One XML element with its attributes, child elements and direct text.
#[derive(Debug, Default)]
pub(super) struct Element {
    pub(super) name: String,
    attributes: Vec<(String, String)>,
    pub(super) children: Vec<Element>,
    text: String,
}

impl Element {
    /// The value of attribute `name`, matched without regard to case.
    pub(super) fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// The first child element called `name`, matched without regard to case.
    pub(super) fn child(&self, name: &str) -> Option<&Element> {
        self.children
            .iter()
            .find(|child| child.name.eq_ignore_ascii_case(name))
    }

    /// Every child element called `name`, in document order.
    pub(super) fn children_named<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Iterator<Item = &'a Element> + 'a {
        self.children
            .iter()
            .filter(move |child| child.name.eq_ignore_ascii_case(name))
    }

    /// The direct text of the element without surrounding white space.
    pub(super) fn text(&self) -> &str {
        self.text.trim()
    }
}

/// Decode `bytes` as UTF-8 or as UTF-16 with a byte order mark.
pub(super) fn decode(bytes: &[u8]) -> Result<String> {
    let utf16 = |big_endian: bool, body: &[u8]| -> Result<String> {
        if !body.len().is_multiple_of(2) {
            bail!("the FOMOD installer XML has a truncated UTF-16 character");
        }
        let units = body.as_chunks::<2>().0.iter().map(|pair| {
            if big_endian {
                u16::from_be_bytes(*pair)
            } else {
                u16::from_le_bytes(*pair)
            }
        });
        char::decode_utf16(units)
            .collect::<std::result::Result<String, _>>()
            .context("the FOMOD installer XML is not valid UTF-16")
    };
    match bytes {
        [0xFF, 0xFE, body @ ..] => utf16(false, body),
        [0xFE, 0xFF, body @ ..] => utf16(true, body),
        [0xEF, 0xBB, 0xBF, body @ ..] => {
            String::from_utf8(body.to_vec()).context("the FOMOD installer XML is not valid UTF-8")
        }
        body => {
            String::from_utf8(body.to_vec()).context("the FOMOD installer XML is not valid UTF-8")
        }
    }
}

/// Parse `text` into its root element.
///
/// A document type declaration is refused, so no entity can expand.
pub(super) fn parse(text: &str) -> Result<Element> {
    let mut reader = Reader::from_str(text);
    let mut stack: Vec<Element> = Vec::new();
    let mut root = None;
    let mut elements = 0usize;
    loop {
        let event = reader
            .read_event()
            .map_err(|error| anyhow!("the FOMOD installer XML is malformed: {error}"))?;
        if root.is_some() && matches!(event, Event::Start(_) | Event::Empty(_)) {
            bail!("the FOMOD installer XML has content after its root element");
        }
        match event {
            Event::Start(start) => {
                elements += 1;
                if elements > MAX_ELEMENTS || stack.len() >= MAX_DEPTH {
                    bail!("the FOMOD installer XML is too large or too deeply nested");
                }
                stack.push(element(&start)?);
            }
            Event::Empty(start) => {
                elements += 1;
                if elements > MAX_ELEMENTS {
                    bail!("the FOMOD installer XML is too large");
                }
                let node = element(&start)?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None => root = Some(node),
                }
            }
            Event::End(_) => {
                let node = stack.pop().context("unbalanced FOMOD installer XML")?;
                match stack.last_mut() {
                    Some(parent) => parent.children.push(node),
                    None => root = Some(node),
                }
            }
            Event::Text(text) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(&text.xml10_content());
                }
            }
            Event::CData(data) => {
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(&data.into_inner());
                }
            }
            Event::GeneralRef(reference) => {
                let resolved = if reference.is_char_ref() {
                    reference
                        .resolve_char_ref()
                        .ok()
                        .flatten()
                        .map(String::from)
                } else {
                    resolve_predefined_entity(&reference.xml10_content()).map(str::to_owned)
                };
                let resolved =
                    resolved.context("the FOMOD installer XML uses an unknown entity")?;
                if let Some(node) = stack.last_mut() {
                    node.text.push_str(&resolved);
                }
            }
            Event::DocType(_) => {
                bail!("the FOMOD installer XML must not declare a document type");
            }
            Event::Decl(_) | Event::Comment(_) | Event::PI(_) => {}
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        bail!("the FOMOD installer XML ends inside an element");
    }
    root.context("the FOMOD installer XML has no root element")
}

fn element(start: &BytesStart<'_>) -> Result<Element> {
    let name = start.local_name().as_ref().to_owned();
    let mut attributes = Vec::new();
    for attribute in start.attributes() {
        let attribute = attribute
            .map_err(|error| anyhow!("the FOMOD installer XML has a bad attribute: {error}"))?;
        let key = attribute.key.local_name().as_ref().to_owned();
        let value = attribute
            .normalized_value(XmlVersion::Implicit1_0)
            .map_err(|error| anyhow!("the FOMOD installer XML has a bad attribute: {error}"))?
            .into_owned();
        attributes.push((key, value));
    }
    Ok(Element {
        name,
        attributes,
        children: Vec::new(),
        text: String::new(),
    })
}
