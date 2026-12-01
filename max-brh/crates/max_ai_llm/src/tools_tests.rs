//! Unit tests of the tool schema (§5.1 "available actions" / §5.2).

use crate::tools::{
    openai_tools, prompt_lines, tool_spec, tool_specs, unit_type_by_token, TOOL_NAMES,
};

#[test]
fn every_tool_is_unique_and_complete() {
    let specs = tool_specs();

    assert_eq!(specs.len(), TOOL_NAMES.len());

    let mut names: Vec<&str> = specs.iter().map(|spec| spec.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), TOOL_NAMES.len(), "tool names must be unique");

    for spec in &specs {
        assert!(
            !spec.description.is_empty(),
            "{} has no description",
            spec.name
        );
        assert_eq!(
            spec.parameters.get("type").and_then(|value| value.as_str()),
            Some("object"),
            "{} must take an object",
            spec.name
        );
        assert!(
            spec.parameters.get("additionalProperties") == Some(&serde_json::Value::Bool(false)),
            "{} must reject unknown fields at the schema level too",
            spec.name
        );
    }
}

#[test]
fn the_wire_schema_mirrors_the_tool_set() {
    let tools = openai_tools();

    assert_eq!(tools.len(), TOOL_NAMES.len());

    for (tool, name) in tools.iter().zip(TOOL_NAMES) {
        assert_eq!(tool["type"], "function");
        assert_eq!(tool["function"]["name"], name);
        assert!(tool["function"]["parameters"].is_object());
    }
}

#[test]
fn the_prompt_block_names_every_tool_and_its_fields() {
    let line = prompt_lines();

    for name in TOOL_NAMES {
        assert!(line.contains(name), "the prompt must list {name}: {line}");
    }

    assert!(line.contains("unit:int"));
    assert!(line.contains("to:int2"));
    assert!(line.contains("building:str"));
    assert!(line.contains("repeat:bool"));
}

#[test]
fn the_tool_lookup_is_exact() {
    assert!(tool_spec("move").is_some());
    assert!(
        tool_spec("upgrade").is_none(),
        "packet 10 needs the view's upgrade table"
    );
    assert!(tool_spec("MOVE").is_none(), "tool names are exact");
    assert!(tool_spec("").is_none());
}

#[test]
fn the_type_tokens_are_the_canonical_table() {
    for unit_type in max_types::enums::UnitType::ALL {
        let token = unit_type.tag();

        assert_eq!(unit_type_by_token(token), Some(*unit_type));
        assert_eq!(
            unit_type_by_token(&token.to_ascii_lowercase()),
            Some(*unit_type)
        );
    }

    assert_eq!(
        unit_type_by_token("tank"),
        Some(max_types::enums::UnitType::Tank)
    );
    assert_eq!(
        unit_type_by_token("LIGHTPLT"),
        Some(max_types::enums::UnitType::LightVehiclePlant)
    );
    assert_eq!(unit_type_by_token("my custom name"), None);
    assert_eq!(unit_type_by_token(""), None);
}
