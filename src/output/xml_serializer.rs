use std::io;

use crate::entity::{serialize_attribute, serialize_cdata, serialize_text};
use crate::error::Error;
use crate::id::NameId;
use crate::output::Normalizer;
use crate::xotdata::{Node, Xot};

use super::fullname::FullnameSerializer;
use super::{Output, OutputToken, Pretty, TokenSerializeParameters};

pub(crate) struct XmlSerializer<'a, N: Normalizer> {
    xot: &'a Xot,
    fullname_serializer: FullnameSerializer<'a>,
    normalizer: N,
    parameters: TokenSerializeParameters,
}

impl<'a, N: Normalizer> XmlSerializer<'a, N> {
    pub(crate) fn new(
        xot: &'a Xot,
        node: Node,
        parameters: TokenSerializeParameters,
        normalizer: N,
    ) -> Self {
        let extra_declarations = xot.namespaces_in_scope(node).collect();
        let fullname_serializer = FullnameSerializer::new(xot, extra_declarations);
        Self {
            xot,
            fullname_serializer,
            normalizer,
            parameters,
        }
    }

    pub(crate) fn serialize<W: io::Write>(
        &mut self,
        w: &mut W,
        outputs: impl Iterator<Item = (Node, Output<'a>)>,
    ) -> Result<(), Error> {
        for (node, output) in outputs {
            self.serialize_node(w, node, output)?;
        }
        Ok(())
    }

    pub(crate) fn serialize_pretty<W: io::Write>(
        &mut self,
        w: &mut W,
        outputs: impl Iterator<Item = (Node, Output<'a>)>,
        suppress: &[NameId],
    ) -> Result<(), Error> {
        const SPACES: &[u8] = &[b' '; 64];
        let is_suppressed = |name_id| suppress.contains(&name_id);
        let mut pretty = Pretty::new(self.xot, is_suppressed, |_| false);
        for (node, output) in outputs {
            let (indentation, newline) = pretty.prettify(node, &output);
            let mut remaining = indentation * 2;
            while remaining > 0 {
                let chunk = remaining.min(SPACES.len());
                w.write_all(&SPACES[..chunk])?;
                remaining -= chunk;
            }
            self.serialize_node(w, node, output)?;
            if newline {
                w.write_all(b"\n")?;
            }
        }
        Ok(())
    }

    /// Write a single output directly to the writer.
    ///
    /// This is the hot serialization path: unlike [`Self::render_output`]
    /// (which stays around for the token-stream API) it does not build an
    /// intermediate [`OutputToken`] string per output.
    pub(crate) fn serialize_node<W: io::Write>(
        &mut self,
        w: &mut W,
        node: Node,
        output: Output<'a>,
    ) -> Result<(), Error> {
        use Output::*;
        match &output {
            StartTagOpen(element) => {
                self.fullname_serializer
                    .push(self.xot.namespace_declarations(node));
                w.write_all(b"<")?;
                w.write_all(
                    self.fullname_serializer
                        .element_fullname(element.name_id)?
                        .as_bytes(),
                )?;
            }
            StartTagClose => {
                if self.xot.first_child(node).is_none() {
                    w.write_all(b"/>")?;
                } else {
                    w.write_all(b">")?;
                }
            }
            EndTag(element) => {
                if self.xot.first_child(node).is_some() {
                    w.write_all(b"</")?;
                    w.write_all(
                        self.fullname_serializer
                            .element_fullname(element.name_id)?
                            .as_bytes(),
                    )?;
                    w.write_all(b">")?;
                }
                self.fullname_serializer
                    .pop(self.xot.has_namespace_declarations(node));
            }
            Prefix(prefix_id, namespace_id) => {
                // we don't want to output the xml prefix
                if *namespace_id == self.xot.xml_namespace() {
                    return Ok(());
                }
                if *prefix_id == self.xot.empty_prefix_id {
                    w.write_all(b" xmlns=\"")?;
                } else {
                    w.write_all(b" xmlns:")?;
                    w.write_all(self.xot.prefix_str(*prefix_id).as_bytes())?;
                    w.write_all(b"=\"")?;
                }
                w.write_all(self.xot.namespace_str(*namespace_id).as_bytes())?;
                w.write_all(b"\"")?;
            }
            Attribute(name_id, value) => {
                let fullname = self.fullname_serializer.attribute_fullname(*name_id)?;
                w.write_all(b" ")?;
                w.write_all(fullname.as_bytes())?;
                w.write_all(b"=\"")?;
                w.write_all(serialize_attribute((*value).into(), &self.normalizer).as_bytes())?;
                w.write_all(b"\"")?;
            }
            Text(text) => {
                // a text node can be a child of an element or document
                let parent = self.xot.parent(node).unwrap();

                let is_cdata_element = if let Some(element) = self.xot.element(parent) {
                    self.parameters
                        .cdata_section_elements
                        .contains(&element.name())
                } else {
                    false
                };

                if is_cdata_element {
                    w.write_all(serialize_cdata((*text).into(), &self.normalizer).as_bytes())?;
                } else {
                    w.write_all(
                        serialize_text(
                            (*text).into(),
                            &self.normalizer,
                            self.parameters.unescaped_gt,
                        )
                        .as_bytes(),
                    )?;
                }
            }
            Comment(text) => {
                w.write_all(b"<!--")?;
                w.write_all(text.as_bytes())?;
                w.write_all(b"-->")?;
            }
            ProcessingInstruction(target, data) => {
                let (target, ns) = self.xot.name_ns_str(*target);
                if !ns.is_empty() {
                    return Err(Error::NamespaceInProcessingInstruction);
                }
                w.write_all(b"<?")?;
                w.write_all(target.as_bytes())?;
                if let Some(data) = data {
                    w.write_all(b" ")?;
                    w.write_all(data.as_bytes())?;
                }
                w.write_all(b"?>")?;
            }
        }
        Ok(())
    }

    pub(crate) fn render_output(
        &mut self,
        node: Node,
        output: &Output<'a>,
    ) -> Result<OutputToken, Error> {
        use Output::*;
        let r = match output {
            StartTagOpen(element) => {
                self.fullname_serializer
                    .push(self.xot.namespace_declarations(node));
                OutputToken {
                    space: false,
                    text: format!(
                        "<{}",
                        self.fullname_serializer.element_fullname(element.name_id)?
                    ),
                }
            }
            StartTagClose => {
                if self.xot.first_child(node).is_none() {
                    OutputToken {
                        space: false,
                        text: "/>".to_string(),
                    }
                } else {
                    OutputToken {
                        space: false,
                        text: ">".to_string(),
                    }
                }
            }
            EndTag(element) => {
                let r = if self.xot.first_child(node).is_some() {
                    OutputToken {
                        space: false,
                        text: format!(
                            "</{}>",
                            self.fullname_serializer.element_fullname(element.name_id)?
                        ),
                    }
                } else {
                    OutputToken {
                        space: false,
                        text: "".to_string(),
                    }
                };
                self.fullname_serializer
                    .pop(self.xot.has_namespace_declarations(node));
                r
            }
            Prefix(prefix_id, namespace_id) => {
                // we don't want to output the xml prefix
                if *namespace_id == self.xot.xml_namespace() {
                    return Ok(OutputToken {
                        space: false,
                        text: "".to_string(),
                    });
                }
                let namespace = self.xot.namespace_str(*namespace_id);
                if *prefix_id == self.xot.empty_prefix_id {
                    OutputToken {
                        space: true,
                        text: format!("xmlns=\"{}\"", namespace),
                    }
                } else {
                    let prefix = self.xot.prefix_str(*prefix_id);
                    OutputToken {
                        space: true,
                        text: format!("xmlns:{}=\"{}\"", prefix, namespace),
                    }
                }
            }
            Attribute(name_id, value) => {
                let fullname = self.fullname_serializer.attribute_fullname(*name_id)?;
                OutputToken {
                    space: true,
                    text: format!(
                        "{}=\"{}\"",
                        fullname,
                        serialize_attribute((*value).into(), &self.normalizer)
                    ),
                }
            }
            Text(text) => {
                // a text node can be a child of an element or document
                let parent = self.xot.parent(node).unwrap();

                let is_cdata_element = if let Some(element) = self.xot.element(parent) {
                    self.parameters
                        .cdata_section_elements
                        .contains(&element.name())
                } else {
                    false
                };

                if is_cdata_element {
                    OutputToken {
                        space: false,
                        text: serialize_cdata((*text).into(), &self.normalizer).to_string(),
                    }
                } else {
                    OutputToken {
                        space: false,
                        text: serialize_text(
                            (*text).into(),
                            &self.normalizer,
                            self.parameters.unescaped_gt,
                        )
                        .to_string(),
                    }
                }
            }
            Comment(text) => OutputToken {
                space: false,
                text: format!("<!--{}-->", text),
            },
            ProcessingInstruction(target, data) => {
                let (target, ns) = self.xot.name_ns_str(*target);
                if !ns.is_empty() {
                    return Err(Error::NamespaceInProcessingInstruction);
                }
                if let Some(data) = data {
                    OutputToken {
                        space: false,
                        text: format!("<?{} {}?>", target, data),
                    }
                } else {
                    OutputToken {
                        space: false,
                        text: format!("<?{}?>", target),
                    }
                }
            }
        };
        Ok(r)
    }
}
