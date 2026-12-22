//! Brings the `Resize` nodes of an old ONNX file up to date.
//!
//! The MiDaS file uses ONNX operator set 10. RTen reads all its operators but `Resize`, which
//! got an unused `roi` input and named its coordinate rule in set 11. RTen reads the other
//! operators by their content, whatever set the file names.

const MODEL_GRAPH: u64 = 7;
const MODEL_OPSET: u64 = 8;
const GRAPH_NODE: u64 = 1;
const NODE_INPUT: u64 = 1;
const NODE_OPERATOR: u64 = 4;
const NODE_ATTRIBUTE: u64 = 5;

/// One field of a protocol buffer message.
struct Field<'a> {
    number: u64,
    /// The content of a string or a nested message, else empty.
    content: &'a [u8],
    /// The value of a number, else 0.
    value: u64,
    /// The whole field as it is in the file.
    raw: &'a [u8],
}

fn varint(data: &mut &[u8]) -> Option<u64> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = data.split_first()?;
        *data = rest;
        value |= u64::from(byte & 0x7F) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

fn fields(mut data: &[u8]) -> Option<Vec<Field<'_>>> {
    let mut fields = Vec::new();
    while !data.is_empty() {
        let start = data;
        let tag = varint(&mut data)?;
        let (mut content, mut value) = (&[][..], 0);
        let length = match tag & 7 {
            0 => {
                value = varint(&mut data)?;
                0
            }
            1 => 8,
            2 => usize::try_from(varint(&mut data)?).ok()?,
            5 => 4,
            _ => return None,
        };
        let (taken, rest) = data.split_at_checked(length)?;
        if tag & 7 == 2 {
            content = taken;
        }
        data = rest;
        fields.push(Field {
            number: tag >> 3,
            content,
            value,
            raw: &start[..start.len() - data.len()],
        });
    }
    Some(fields)
}

fn write_varint(mut value: u64, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn write_bytes(number: u64, content: &[u8], out: &mut Vec<u8>) {
    write_varint(number << 3 | 2, out);
    write_varint(content.len() as u64, out);
    out.extend_from_slice(content);
}

fn write_text_attribute(name: &str, value: &str, out: &mut Vec<u8>) {
    let mut attribute = Vec::new();
    write_bytes(1, name.as_bytes(), &mut attribute);
    write_bytes(4, value.as_bytes(), &mut attribute);
    // Field 20 is the type; 3 is a string.
    write_varint(20 << 3, &mut attribute);
    write_varint(3, &mut attribute);
    write_bytes(NODE_ATTRIBUTE, &attribute, out);
}

fn is_resize(node: &[Field<'_>]) -> bool {
    node.iter()
        .any(|field| field.number == NODE_OPERATOR && field.content == b"Resize")
}

fn resize_11(node: &[Field<'_>]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut inputs = 0;
    for field in node {
        if field.number == NODE_INPUT {
            inputs += 1;
            if inputs == 2 {
                // An empty name: no `roi`.
                write_bytes(NODE_INPUT, b"", &mut out);
            }
        }
        out.extend_from_slice(field.raw);
    }
    write_text_attribute("coordinate_transformation_mode", "asymmetric", &mut out);
    write_text_attribute("nearest_mode", "floor", &mut out);
    out
}

/// The same model with `Resize` nodes of operator set 11, or `None` if it needs no change.
/// A damaged file also gives `None`; the reader then names what is wrong with it.
pub(crate) fn upgrade_resize(model: &[u8]) -> Option<Vec<u8>> {
    let fields_of_model = fields(model)?;
    // An operator set has a name (field 1, empty for ONNX's own) and a version (field 2).
    let is_set_10 = |field: &Field<'_>| {
        field.number == MODEL_OPSET
            && fields(field.content).is_some_and(|set| {
                set.iter().all(|f| f.number != 1 || f.content.is_empty())
                    && set.iter().any(|f| f.number == 2 && f.value == 10)
            })
    };
    if !fields_of_model.iter().any(is_set_10) {
        return None;
    }
    let mut out = Vec::with_capacity(model.len() + 1024);
    for field in &fields_of_model {
        if is_set_10(field) {
            write_bytes(MODEL_OPSET, &[2 << 3, 11], &mut out);
        } else if field.number == MODEL_GRAPH {
            let mut graph = Vec::with_capacity(field.content.len() + 1024);
            for part in fields(field.content)? {
                let node = (part.number == GRAPH_NODE).then(|| fields(part.content));
                match node.flatten().filter(|node| is_resize(node)) {
                    Some(node) => write_bytes(GRAPH_NODE, &resize_11(&node), &mut graph),
                    None => graph.extend_from_slice(part.raw),
                }
            }
            write_bytes(MODEL_GRAPH, &graph, &mut out);
        } else {
            out.extend_from_slice(field.raw);
        }
    }
    Some(out)
}
