//! Credentials for others in a request, such as those of an MCP server or in the address of a picture.
//!
//! No description names them, because a request can have fields that `scm` does not know. So they are found by the
//! name of their field, as in `resource/guess.rs`.

use serde_json::Value;

use crate::redact::{self, HIDDEN};
use crate::resource::guess::{is_secret_in_query, is_suspect};
use crate::resource::is_mask;

/// What is in these is for the model, and has names that the user makes up: a `token` there is an ordinary word.
const OF_THE_MODEL: &[&str] = &[
    "input_examples",
    "input_schema",
    "logprobs",
    "parameters",
    "questions",
    "schema",
    "state",
];

/// Hides every credential in `request` from now on, wherever it turns up. Returns the request as it may be shown,
/// which also lacks those that are too short to be hidden elsewhere.
pub(super) fn hide(request: &Value) -> Value {
    let mut shown = request.clone();
    walk(&mut shown, "");
    shown
}

fn walk(value: &mut Value, pointer: &str) {
    match value {
        Value::String(text) if is_suspect(pointer) => {
            if !text.is_empty() && !is_mask(text) {
                let _ = redact::learn(text);
                // There can be a word such as `Bearer` before it.
                redact::learn_basic(text);
                redact::learn_words(text);
                *text = HIDDEN.into();
            }
        }
        Value::String(text) if is_address(pointer, text) => {
            redact::learn_address(text, is_secret_in_query);
            *text = redact::address(text);
        }
        Value::Array(list) => {
            for (index, value) in list.iter_mut().enumerate() {
                walk(value, &format!("{pointer}/{index}"));
            }
        }
        Value::Object(fields) => {
            for (name, value) in fields {
                // At the top, `input` is what is asked. Further down it is that of a tool.
                let is_of_a_tool = name == "input" && !pointer.is_empty();
                if !is_of_a_tool && !OF_THE_MODEL.contains(&name.as_str()) {
                    let name = name.replace('~', "~0").replace('/', "~1");
                    walk(value, &format!("{pointer}/{name}"));
                }
            }
        }
        _ => {}
    }
}

/// Whether it is an address by its name too, as in `image_url`. A prompt can start with one, and a picture can be
/// in a `data:` address.
fn is_address(pointer: &str, text: &str) -> bool {
    let name = pointer.to_ascii_lowercase();
    let is_named = name.ends_with("url") || name.ends_with("uri");
    is_named && text.contains("://") && !text.starts_with("data:")
}
