use nodeless_core::{NodelessError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplatePart {
    Literal(String),
    Expression(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedTemplate {
    Literal(String),
    SingleExpression(String),
    Interpolated(Vec<TemplatePart>),
}

pub fn parse_template(raw: &str) -> Result<ParsedTemplate> {
    if !raw.starts_with('=') {
        return Ok(ParsedTemplate::Literal(raw.to_string()));
    }

    let rest = &raw[1..];
    if !rest.contains("{{") {
        return Ok(ParsedTemplate::Literal(rest.to_string()));
    }

    let bytes = rest.as_bytes();
    let len = bytes.len();
    let mut parts = Vec::new();
    let mut cursor = 0usize;

    while cursor < len {
        let Some(rel_open) = rest[cursor..].find("{{") else {
            parts.push(TemplatePart::Literal(rest[cursor..].to_string()));
            break;
        };
        let open_idx = cursor + rel_open;
        if open_idx > cursor {
            parts.push(TemplatePart::Literal(rest[cursor..open_idx].to_string()));
        }

        let expr_start = open_idx + 2;
        let expr_end = find_expression_end(bytes, expr_start).ok_or_else(|| {
            NodelessError::ExpressionError {
                expression: raw.to_string(),
                message: "Unclosed expression '{{'".to_string(),
            }
        })?;

        let expr = rest[expr_start..expr_end].trim().to_string();
        parts.push(TemplatePart::Expression(expr));
        cursor = expr_end + 2;
    }

    if parts.len() == 1
        && let TemplatePart::Expression(expr) = &parts[0]
    {
        return Ok(ParsedTemplate::SingleExpression(expr.clone()));
    }

    Ok(ParsedTemplate::Interpolated(parts))
}

fn find_expression_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    let mut brace_depth = 0usize;
    let mut in_string: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(quote) = in_string {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == quote {
                in_string = None;
            }
            i += 1;
            continue;
        }

        match b {
            b'\'' | b'"' | b'`' => {
                in_string = Some(b);
                i += 1;
            }
            b'{' => {
                brace_depth += 1;
                i += 1;
            }
            b'}' => {
                if brace_depth > 0 {
                    brace_depth -= 1;
                    i += 1;
                } else if i + 1 < bytes.len() && bytes[i + 1] == b'}' {
                    return Some(i);
                } else {
                    i += 1;
                }
            }
            _ => {
                i += 1;
            }
        }
    }

    None
}
