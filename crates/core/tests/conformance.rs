//! Differential tests against the pinned PHP 8.4 / libxml oracle.
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod support;

use laravel_rust_html_to_markdown_core::{
    Coerce, Configuration, ConversionContext, Converter, Document, Element, Environment, HtmlConverter,
    HtmlToMarkdownError, Options, RawHtml, converters::TableConverter,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const CONFORMANCE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance");

fn run_group(group: &str) -> Result<(), Box<dyn std::error::Error>> {
    let read = |folder| -> Result<Value, Box<dyn std::error::Error>> {
        Ok(serde_json::from_slice(&std::fs::read(format!(
            "{CONFORMANCE}/{folder}/{group}.json"
        ))?)?)
    };
    let fixture = read("fixtures")?;
    let cases = read("cases")?;
    let inputs = cases["cases"].as_array().ok_or("missing inputs")?;
    let outputs = fixture["cases"].as_array().ok_or("missing outputs")?;
    assert_eq!(inputs.len(), outputs.len());
    assert_eq!(
        fixture["generated_by"]["packages"]["league/html-to-markdown"],
        "5.2.4"
    );
    let mut failures = Vec::new();
    for (input, expected) in inputs.iter().zip(outputs) {
        assert_eq!(input["id"], expected["id"]);
        let id = string(&input["id"]);
        let actual = dispatch(input)?;
        let php = &expected["out"];
        if !intentional_difference(group, id, php, &actual) && php != &actual {
            let mismatch = format!(
                "{group}#{id}\n  PHP  {}\n  Rust {}",
                display(php),
                display(&actual)
            );
            failures.push(mismatch);
        }
    }
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
    Ok(())
}

fn display(value: &Value) -> String {
    let printed = value.to_string();
    let end = printed.ceil_char_boundary(450.min(printed.len()));
    printed[..end].to_owned()
}

fn intentional_difference(group: &str, id: &str, php: &Value, rust: &Value) -> bool {
    let (php_expected, rust_expected) = match (group, id) {
        ("edge", "repeated-list") => (json!(["- A\n- B", "* A\n* B"]), json!(["- A\n- B", "- A\n- B"])),
        ("upstream", "malformed-html-2") => (
            json!("***Strong italic*** Regular text"),
            json!("***Strong italic*** *Regular text*"),
        ),
        _ => return false,
    };
    assert_eq!(php, &php_expected, "PHP {group}#{id}");
    assert_eq!(rust, &rust_expected, "Rust {group}#{id}");
    true
}

fn string(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
fn options(value: &Value) -> Options {
    value.as_object().cloned().unwrap_or_default()
}

fn outcome(result: Result<String, HtmlToMarkdownError>) -> Value {
    match result {
        Ok(value) => json!(value),
        Err(error) => json!({"error": error.to_string()}),
    }
}

struct Custom(&'static str);
impl Converter for Custom {
    fn supported_tags(&self) -> &[&str] {
        std::slice::from_ref(&self.0)
    }
    fn convert(&self, e: &Element<'_>, _: &mut ConversionContext<'_>) -> Result<String, HtmlToMarkdownError> {
        if self.0 == "blink" {
            Err(HtmlToMarkdownError::Converter("Failed".into()))
        } else {
            Ok(format!("`{}`", e.value()))
        }
    }
}

fn dispatch(case: &Value) -> Result<Value, Box<dyn std::error::Error>> {
    let html = string(&case["html"]);
    Ok(match case["fn"].as_str().unwrap_or("convert") {
        "sanitize" => json!(HtmlConverter::sanitize(html)),
        "bookstack" => outcome(support::bookstack(html)),
        "coerce" => outcome(if let Some(s) = case["stringable"].as_str() {
            Ok(Coerce::display(&s))
        } else {
            Coerce::to_string(&case["value"])
        }),
        "defaults" => json!(Configuration::default().options()),
        "pi_element" => {
            let doc = Document::parse(html)?;
            let pi = std::iter::successors(Some(doc.root()), Element::next)
                .find(|e| e.tag_name() == "inside")
                .ok_or("no inside PI")?;
            json!({
                "tag": pi.tag_name(),
                "value": pi.value(),
                "canonical": pi.children_as_string(),
                "raw": RawHtml::from_element(&pi),
                "next": pi.next().map(|n| n.tag_name()),
            })
        }
        "configuration" => {
            let mut cfg = Configuration::new(options(&case["options"]));
            cfg.merge(options(&case["merge"]));
            let merged = cfg.options().clone();
            cfg.replace(options(&case["replace"])).set_option("custom", "set");
            json!([merged, cfg.options()])
        }
        "element" => {
            let doc = Document::parse(html)?;
            let element = std::iter::successors(Some(doc.root()), Element::next)
                .find(|e| e.tag_name() == "div")
                .ok_or("no div")?;
            json!({
                "canonical": element.children_as_string(), "raw": RawHtml::from_element(&element),
                "value": element.value(), "positions": element.children().iter().map(Element::sibling_position).collect::<Vec<_>>(),
                "detached": doc.root().sibling_position(), "ancestor": element.is_descendant_of(&["body"]),
                "self_ancestor": element.is_descendant_of(&["div"]), "next": element.next().map(|n| n.tag_name()),
                "equal": element.equals(&doc.get(element.node_id()).ok_or("no div handle")?),
            })
        }
        "environment" => {
            let mut cfg = Configuration::default();
            cfg.set_option("custom", "configured");
            let mut env = Environment::create_default(cfg);
            let initial = env.converter_for_tag("code").supported_tags() == ["code"];
            env.add_converter(Custom("blink")).add_converter(Custom("code"));
            let replaced = HtmlConverter::with_environment(env.clone())
                .convert("<code><span>Oak</span></code>")?
                == "`Oak`";
            json!([
                initial,
                replaced,
                std::ptr::eq(env.converter_for_tag("x"), env.converter_for_tag("_default")),
                env.config().get_option("custom")
            ])
        }
        "convert" => {
            let mut converter = HtmlConverter::with_options(options(&case["options"]));
            for extension in case["extensions"].as_array().into_iter().flatten() {
                let env = converter.environment_mut();
                match string(extension) {
                    "table" => {
                        env.add_converter(TableConverter);
                    }
                    "custom-code" => {
                        env.add_converter(Custom("code"));
                    }
                    "custom-pi" => {
                        env.add_converter(Custom("inside"));
                    }
                    "failing" => {
                        env.add_converter(Custom("blink"));
                    }
                    other => return Err(format!("unknown extension {other}").into()),
                }
            }
            if let Some(calls) = case["calls"].as_array() {
                json!(
                    calls
                        .iter()
                        .map(|v| outcome(converter.convert(string(v))))
                        .collect::<Vec<_>>()
                )
            } else {
                let repeated;
                let html = if let Some(repeat) = case["repeat"].as_array() {
                    let count = usize::try_from(repeat[2].as_u64().ok_or("missing count")?)?;
                    repeated = format!(
                        "{}{}{}",
                        string(&repeat[0]),
                        string(&repeat[1]).repeat(count),
                        string(&repeat[3])
                    );
                    repeated.as_str()
                } else {
                    html
                };
                outcome(converter.convert(html).map(|markdown| {
                    if case["digest"].as_bool() == Some(true) {
                        format!("{:x}", Sha256::digest(markdown))
                    } else {
                        markdown
                    }
                }))
            }
        }
        other => return Err(format!("unknown function {other}").into()),
    })
}

#[test]
fn upstream_cases() -> Result<(), Box<dyn std::error::Error>> {
    run_group("upstream")
}

#[test]
fn edge_cases() -> Result<(), Box<dyn std::error::Error>> {
    run_group("edge")
}

#[test]
fn api_cases() -> Result<(), Box<dyn std::error::Error>> {
    run_group("api")
}

#[test]
fn pathological_cases() -> Result<(), Box<dyn std::error::Error>> {
    run_group("pathological")
}
