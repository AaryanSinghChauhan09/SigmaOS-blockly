//! Blockly workspace model: JSON serialization parse/render,
//! block tree with inputs/fields/next-previous connections,
//! and variable management.
#![forbid(unsafe_code)]
use std::collections::BTreeMap;

/// A parsed workspace (top-level JSON object subset).
#[derive(Debug, Clone, Default)]
pub struct Workspace {
    /// `blocks.blocks` entries keyed by block id.
    pub blocks: BTreeMap<String, Block>,
    /// `variables` list: [{"name":..,"id":..,"type":..}].
    pub variables: Vec<Variable>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Variable {
    pub name: String,
    pub id: String,
    pub var_type: Option<String>,
}

/// One block instance.
#[derive(Debug, Clone)]
pub struct Block {
    pub id: String,
    /// Block type key (e.g. "logic_compare", "math_number").
    pub kind: String,
    /// `x`,`y` workspace coords (top-level blocks only).
    pub x: Option<i64>,
    pub y: Option<i64>,
    /// `next` block id.
    pub next: Option<String>,
    /// `parent` id for statement inputs? (Blockly uses inputs)
    pub inputs: BTreeMap<String, Input>,
    pub fields: BTreeMap<String, Field>,
}

#[derive(Debug, Clone)]
pub struct Input {
    /// `name` of the input.
    pub name: String,
    /// Block id of the connected block (None = empty).
    pub block: Option<String>,
    /// Shadow block id if any.
    pub shadow: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    Str(String),
    Num(f64),
    Bool(bool),
    Angle(f64),
    Color(String),
    Variable { name: String, id: String },
    Other(String),
}

// ---------- minimal JSON parser (subset sufficient for workspace) ----------

#[derive(Debug, Clone, PartialEq)]
enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn value(&mut self) -> Option<J> {
        self.ws();
        match self.peek()? {
            b'{' => self.obj(),
            b'[' => self.arr(),
            b'"' => self.string().map(J::Str),
            b't' => self.lit("true", J::Bool(true)),
            b'f' => self.lit("false", J::Bool(false)),
            b'n' => self.lit("null", J::Null),
            _ => self.num(),
        }
    }
    fn lit(&mut self, s: &str, v: J) -> Option<J> {
        if self.b[self.i..].starts_with(s.as_bytes()) {
            self.i += s.len();
            Some(v)
        } else {
            None
        }
    }
    fn string(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                b'"' => return Some(out),
                b'\\' => {
                    let e = self.peek()?;
                    self.i += 1;
                    out.push(match e {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'u' => {
                            // skip \uXXXX (BMP only approximation)
                            let hex: String = self.b[self.i..self.i + 4.min(self.b.len() - self.i)]
                                .iter()
                                .map(|&x| x as char)
                                .collect();
                            self.i += 4.min(self.b.len() - self.i);
                            char::from_u32(u32::from_str_radix(&hex, 16).unwrap_or(0))
                                .unwrap_or('\u{FFFD}')
                        }
                        _ => e as char,
                    });
                }
                _ => out.push(c as char),
            }
        }
        None
    }
    fn num(&mut self) -> Option<J> {
        let start = self.i;
        while self
            .peek()
            .map(|c| c.is_ascii_digit() || b"-+.eE".contains(&c))
            .unwrap_or(false)
        {
            self.i += 1;
        }
        std::str::from_utf8(&self.b[start..self.i])
            .ok()?
            .parse::<f64>()
            .ok()
            .map(J::Num)
    }
    fn arr(&mut self) -> Option<J> {
        self.i += 1;
        let mut v = Vec::new();
        loop {
            self.ws();
            match self.peek()? {
                b']' => {
                    self.i += 1;
                    return Some(J::Arr(v));
                }
                b',' => {
                    self.i += 1;
                }
                _ => v.push(self.value()?),
            }
        }
    }
    fn obj(&mut self) -> Option<J> {
        self.i += 1;
        let mut v = Vec::new();
        loop {
            self.ws();
            match self.peek()? {
                b'}' => {
                    self.i += 1;
                    return Some(J::Obj(v));
                }
                b',' => {
                    self.i += 1;
                }
                b'"' => {
                    let k = self.string()?;
                    self.ws();
                    if self.peek()? != b':' {
                        return None;
                    }
                    self.i += 1;
                    let val = self.value()?;
                    v.push((k, val));
                }
                _ => return None,
            }
        }
    }
}

fn parse_json(text: &str) -> Option<J> {
    let mut p = P {
        b: text.as_bytes(),
        i: 0,
    };
    p.value()
}

// ---------- workspace conversion ----------

fn jstr(j: &J) -> Option<String> {
    match j {
        J::Str(s) => Some(s.clone()),
        J::Num(n) => Some(n.to_string()),
        J::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn field_from_json(name: &str, j: &J) -> Option<(String, Field)> {
    match j {
        J::Str(s) => {
            if name == "VAR" {
                // variable field serialized as id string; resolved later
                Some((
                    name.into(),
                    Field::Variable {
                        name: s.clone(),
                        id: s.clone(),
                    },
                ))
            } else {
                Some((name.into(), Field::Str(s.clone())))
            }
        }
        J::Num(n) => Some((name.into(), Field::Num(*n))),
        J::Bool(b) => Some((name.into(), Field::Bool(*b))),
        J::Obj(_) | J::Arr(_) => Some((name.into(), Field::Other(serde_like(j)))),
        _ => None,
    }
}

fn serde_like(j: &J) -> String {
    match j {
        J::Str(s) => format!("\"{s}\""),
        J::Num(n) => n.to_string(),
        J::Bool(b) => b.to_string(),
        J::Null => "null".into(),
        J::Arr(a) => format!(
            "[{}]",
            a.iter().map(serde_like).collect::<Vec<_>>().join(",")
        ),
        J::Obj(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("\"{k}\":{}", serde_like(v)))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

fn obj_get<'a>(j: &'a J, key: &str) -> Option<&'a J> {
    if let J::Obj(o) = j {
        o.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    } else {
        None
    }
}

/// Parse a workspace JSON string.
pub fn parse_workspace(text: &str) -> Option<Workspace> {
    let root = parse_json(text)?;
    let mut ws = Workspace::default();
    // variables
    if let Some(J::Arr(vars)) = obj_get(&root, "variables") {
        for v in vars {
            let name = obj_get(v, "name").and_then(jstr).unwrap_or_default();
            let id = obj_get(v, "id").and_then(jstr).unwrap_or_default();
            let var_type = obj_get(v, "type").and_then(jstr);
            ws.variables.push(Variable { name, id, var_type });
        }
    }
    // blocks
    let blocks_obj = obj_get(&root, "blocks").and_then(|b| obj_get(b, "blocks"));
    if let Some(J::Arr(items)) = blocks_obj {
        for item in items {
            let id = obj_get(item, "id").and_then(jstr).unwrap_or_default();
            let kind = obj_get(item, "type").and_then(jstr).unwrap_or_default();
            let x = obj_get(item, "x").and_then(|j| match j {
                J::Num(n) => Some(*n as i64),
                _ => None,
            });
            let y = obj_get(item, "y").and_then(|j| match j {
                J::Num(n) => Some(*n as i64),
                _ => None,
            });
            let next = obj_get(item, "next").and_then(jstr);
            let mut block = Block {
                id: id.clone(),
                kind,
                x,
                y,
                next,
                inputs: BTreeMap::new(),
                fields: BTreeMap::new(),
            };
            if let Some(J::Obj(fields)) = obj_get(item, "fields") {
                for (k, v) in fields {
                    if let Some((fk, fv)) = field_from_json(k, v) {
                        block.fields.insert(fk, fv);
                    }
                }
            }
            if let Some(J::Obj(inputs)) = obj_get(item, "inputs") {
                for (k, v) in inputs {
                    let mut inp = Input {
                        name: k.clone(),
                        block: None,
                        shadow: None,
                    };
                    if let Some(b) = obj_get(v, "block") {
                        inp.block = jstr(b);
                    }
                    if let Some(sh) = obj_get(v, "shadow") {
                        inp.shadow = jstr(sh);
                    }
                    // inline block object
                    if matches!(v, J::Obj(_)) && inp.block.is_none() {
                        if let Some(bid) = obj_get(v, "id").and_then(jstr) {
                            inp.block = Some(bid);
                        }
                    }
                    block.inputs.insert(k.clone(), inp);
                }
            }
            ws.blocks.insert(id, block);
        }
    }
    Some(ws)
}

/// Top-level blocks (no parent statement input references them).
pub fn top_level(ws: &Workspace) -> Vec<&Block> {
    let mut child_ids = std::collections::BTreeSet::new();
    for b in ws.blocks.values() {
        for i in b.inputs.values() {
            if let Some(id) = &i.block {
                child_ids.insert(id.clone());
            }
            if let Some(id) = &i.shadow {
                child_ids.insert(id.clone());
            }
        }
        // next-chain members are not top-level either unless they're
        // statement stacks attached to inputs — keep them separate
    }
    ws.blocks
        .values()
        .filter(|b| !child_ids.contains(&b.id))
        .collect()
}

/// Follow `next` chain from a block.
pub fn next_chain<'a>(ws: &'a Workspace, start: &str) -> Vec<&'a Block> {
    let mut out = Vec::new();
    let mut cur = ws.blocks.get(start);
    while let Some(b) = cur {
        out.push(b);
        cur = b.next.as_ref().and_then(|n| ws.blocks.get(n));
    }
    out
}

/// Render workspace back to JSON (lossy but valid).
pub fn render(ws: &Workspace) -> String {
    let mut s = String::from("{\"blocks\":{\"blocks\":[");
    let mut first = true;
    for b in ws.blocks.values() {
        if !first {
            s.push(',');
        }
        first = false;
        s.push_str(&format!(
            "{{\"id\":{},\"type\":{},",
            jquote(&b.id),
            jquote(&b.kind)
        ));
        if let (Some(x), Some(y)) = (b.x, b.y) {
            s.push_str(&format!("\"x\":{x},\"y\":{y},"));
        }
        if let Some(n) = &b.next {
            s.push_str(&format!("\"next\":{},", jquote(n)));
        }
        if !b.fields.is_empty() {
            s.push_str("\"fields\":{");
            for (i, (k, v)) in b.fields.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                s.push_str(&format!("{}:{}", jquote(k), field_json(v)));
            }
            s.push_str("},");
        }
        if !b.inputs.is_empty() {
            s.push_str("\"inputs\":{");
            for (i, (k, v)) in b.inputs.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                s.push_str(&format!("{}:{{", jquote(k)));
                if let Some(bl) = &v.block {
                    s.push_str(&format!("\"block\":{}", jquote(bl)));
                }
                if let Some(sh) = &v.shadow {
                    s.push_str(&format!(",\"shadow\":{}", jquote(sh)));
                }
                s.push('}');
            }
            s.push_str("},");
        }
        // remove trailing comma
        if s.ends_with(',') {
            s.pop();
        }
        s.push('}');
    }
    s.push_str("],\"languageVersion\":0},\"variables\":[");
    for (i, v) in ws.variables.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!(
            "{{\"name\":{},\"id\":{}}}",
            jquote(&v.name),
            jquote(&v.id)
        ));
    }
    s.push_str("]}");
    s
}

fn jquote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

fn field_json(f: &Field) -> String {
    match f {
        Field::Str(s) | Field::Other(s) => jquote(s),
        Field::Num(n) => n.to_string(),
        Field::Bool(b) => b.to_string(),
        Field::Angle(n) => n.to_string(),
        Field::Color(c) => jquote(c),
        Field::Variable { id, .. } => jquote(id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WS: &str = r#"{
  "blocks": {"blocks": [
    {"id": "b1", "type": "controls_if", "x": 10, "y": 20,
     "inputs": {"DO0": {"block": "b2"}},
     "next": "b3"},
    {"id": "b2", "type": "text_print",
     "inputs": {"TEXT": {"block": "b4"}},
     "fields": {"TEXT": "hello"}},
    {"id": "b4", "type": "text", "fields": {"TEXT": "world"}},
    {"id": "b3", "type": "math_number", "fields": {"NUM": 42}}
  ], "languageVersion": 0},
  "variables": [{"name": "score", "id": "var1", "type": ""}]
}"#;

    #[test]
    fn parses_workspace() {
        let ws = parse_workspace(WS).unwrap();
        assert_eq!(ws.blocks.len(), 4);
        assert_eq!(ws.variables[0].name, "score");
        let b1 = &ws.blocks["b1"];
        assert_eq!(b1.kind, "controls_if");
        assert_eq!(b1.next.as_deref(), Some("b3"));
        assert_eq!(b1.inputs["DO0"].block.as_deref(), Some("b2"));
        assert_eq!(ws.blocks["b2"].fields["TEXT"], Field::Str("hello".into()));
        assert_eq!(ws.blocks["b3"].fields["NUM"], Field::Num(42.0));
    }

    #[test]
    fn next_chain_follows() {
        let ws = parse_workspace(WS).unwrap();
        let chain = next_chain(&ws, "b1");
        assert_eq!(chain.len(), 2);
        assert_eq!(chain[0].id, "b1");
        assert_eq!(chain[1].id, "b3");
    }

    #[test]
    fn top_level_excludes_children() {
        let ws = parse_workspace(WS).unwrap();
        let tops = top_level(&ws);
        // b2,b4 are input children; b3 is next of b1 (still top-level stack)
        assert!(tops.iter().any(|b| b.id == "b1"));
        assert!(!tops.iter().any(|b| b.id == "b2"));
        assert!(!tops.iter().any(|b| b.id == "b4"));
    }

    #[test]
    fn roundtrip_render() {
        let ws = parse_workspace(WS).unwrap();
        let json = render(&ws);
        let ws2 = parse_workspace(&json).unwrap();
        assert_eq!(ws2.blocks.len(), ws.blocks.len());
        assert_eq!(ws2.blocks["b1"].next.as_deref(), Some("b3"));
    }
}
