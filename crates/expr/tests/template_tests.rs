use nodeless_core::NodelessError;
use nodeless_expr::{ParsedTemplate, TemplatePart, parse_template};

#[test]
fn plain_string_without_equals_is_literal() {
    let parsed = parse_template("Olá {{ $json.nome }}").unwrap();
    assert_eq!(
        parsed,
        ParsedTemplate::Literal("Olá {{ $json.nome }}".to_string())
    );
}

#[test]
fn equals_without_braces_uses_fast_literal_shortcut() {
    let parsed = parse_template("=texto fixo").unwrap();
    assert_eq!(parsed, ParsedTemplate::Literal("texto fixo".to_string()));
}

#[test]
fn pure_expression_returns_single_expression() {
    let parsed = parse_template("={{ $json.idade + 1 }}").unwrap();
    assert_eq!(
        parsed,
        ParsedTemplate::SingleExpression("$json.idade + 1".to_string())
    );
}

#[test]
fn pure_expression_trims_inner_whitespace_but_preserves_outer_whitespace() {
    let pure = parse_template("={{  $json.x  }}").unwrap();
    assert_eq!(
        pure,
        ParsedTemplate::SingleExpression("$json.x".to_string())
    );

    let padded = parse_template("= {{ $json.x }}").unwrap();
    assert_eq!(
        padded,
        ParsedTemplate::Interpolated(vec![
            TemplatePart::Literal(" ".to_string()),
            TemplatePart::Expression("$json.x".to_string()),
        ])
    );
}

#[test]
fn mixed_interpolation_parses_multiple_parts() {
    let parsed = parse_template("=Olá {{ $json.nome }}, idade {{ $json.idade }}!").unwrap();
    assert_eq!(
        parsed,
        ParsedTemplate::Interpolated(vec![
            TemplatePart::Literal("Olá ".to_string()),
            TemplatePart::Expression("$json.nome".to_string()),
            TemplatePart::Literal(", idade ".to_string()),
            TemplatePart::Expression("$json.idade".to_string()),
            TemplatePart::Literal("!".to_string()),
        ])
    );
}

#[test]
fn expression_containing_js_object_literal_braces_parses_correctly() {
    let parsed = parse_template("={{ ({ a: 1, b: 2 }) }}").unwrap();
    assert_eq!(
        parsed,
        ParsedTemplate::SingleExpression("({ a: 1, b: 2 })".to_string())
    );
}

#[test]
fn unclosed_expression_returns_expression_error() {
    let err = parse_template("=Olá {{ $json.nome").unwrap_err();
    assert!(matches!(err, NodelessError::ExpressionError { .. }));
}
