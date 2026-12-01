//! Translating an EXE2 [`Style`] (`StyleType × Element × Level`) into engine setup facts.

use crate::Style;
use saito_battle::rules::Fact;
use saito_content_api::Value;

/// Convert an EXE2 [`Style`] into a setup fact record
/// (`{ style = <name>, element = <name>, level = <1..=3> }`).
pub fn style_fact<'c>(style: Style) -> Fact<'c> {
    Fact::Record(vec![
        ("style", Fact::Name(style.kind.name())),
        ("element", Fact::Name(style.element.name())),
        ("level", Fact::Value(Value::Int(style.level as i64))),
    ])
}
