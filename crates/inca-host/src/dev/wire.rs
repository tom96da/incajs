// Copyright (c) 2026 tom96da
// SPDX-License-Identifier: MIT OR Apache-2.0

//! JSON-RPC 2.0 over newline-delimited JSON, the protocol the host speaks
//! under `--dev` on stdin/stdout.

use inca_jsenv::EngineError;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const JSONRPC: &str = "2.0";

/// The revision of this host's own method set, reported in the `ready`
/// notification. Bump it whenever a change would break a client written
/// against the old shape.
pub const PROTOCOL_VERSION: u32 = 0;

/// A method name this host implements natively.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Reload,
    Shutdown,
    /// A request of the automation feature, run in the host.
    #[cfg(any(test, feature = "automation"))]
    Automation(Automation),
}

/// A request of the automation feature.
#[cfg(any(test, feature = "automation"))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Automation {
    Click,
    Snapshot,
    WaitIdle,
    Type,
    Select,
}

impl Method {
    /// Matches a decoded `method` string against a name this host
    /// implements, case-sensitive.
    fn named(name: &str) -> Option<Self> {
        match name {
            "reload" => Some(Method::Reload),
            "shutdown" => Some(Method::Shutdown),
            #[cfg(any(test, feature = "automation"))]
            "click" => Some(Method::Automation(Automation::Click)),
            #[cfg(any(test, feature = "automation"))]
            "snapshot" => Some(Method::Automation(Automation::Snapshot)),
            #[cfg(any(test, feature = "automation"))]
            "waitIdle" => Some(Method::Automation(Automation::WaitIdle)),
            #[cfg(any(test, feature = "automation"))]
            "type" => Some(Method::Automation(Automation::Type)),
            #[cfg(any(test, feature = "automation"))]
            "select" => Some(Method::Automation(Automation::Select)),
            _ => None,
        }
    }
}

/// One decoded stdin line. `id` is absent for a notification, which takes no
/// response; a request's response must echo it back unchanged.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    /// A method this host implements natively.
    Call {
        id: Option<Value>,
        method: Method,
        /// The request's `params`, read by the automation requests.
        #[cfg(any(test, feature = "automation"))]
        params: Option<Value>,
    },
    /// A method this host doesn't implement, kept with its own name and
    /// `params` so the caller can decide what to do with it: a request still
    /// answers `-32601`, but a notification goes to the loading app while a
    /// load is pending, and to the running app otherwise, as
    /// `__inca_dev__.receive(method, paramsJson)`.
    Unrecognized {
        id: Option<Value>,
        method: String,
        params: Option<Value>,
    },
    Empty,
}

/// The codes this host answers with: reserved codes of JSON-RPC and codes from the range it
/// leaves to the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    ParseError,
    InvalidRequest,
    MethodNotFound,
    InternalError,
    BundleFailed,
    #[cfg(any(test, feature = "automation", feature = "test-support"))]
    InvalidParams,
    #[cfg(any(test, feature = "automation", feature = "test-support"))]
    Unavailable,
}

impl ErrorCode {
    pub(super) fn code(self) -> i32 {
        match self {
            ErrorCode::ParseError => -32700,
            ErrorCode::InvalidRequest => -32600,
            ErrorCode::MethodNotFound => -32601,
            ErrorCode::InternalError => -32603,
            ErrorCode::BundleFailed => -32000,
            #[cfg(any(test, feature = "automation", feature = "test-support"))]
            ErrorCode::InvalidParams => -32602,
            #[cfg(any(test, feature = "automation", feature = "test-support"))]
            ErrorCode::Unavailable => -32001,
        }
    }
}

/// What JSON-RPC leaves to the application, used for the half of a thrown
/// JS value that isn't its message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ErrorData {
    stack: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RpcError {
    code: i32,
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<ErrorData>,
}

/// A line this host writes back.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Outgoing {
    Result {
        jsonrpc: &'static str,
        id: Value,
        result: Value,
    },
    Failure {
        jsonrpc: &'static str,
        id: Value,
        error: RpcError,
    },
    Notification {
        jsonrpc: &'static str,
        method: String,
        params: Value,
    },
}

impl Outgoing {
    /// A notification carrying an arbitrary `method` name, which is how a bundler
    /// integration and the running app trade messages this host never reads
    /// itself.
    #[must_use]
    pub fn notification(method: impl Into<String>, params: Value) -> Self {
        Outgoing::Notification {
            jsonrpc: JSONRPC,
            method: method.into(),
            params,
        }
    }

    /// A success response carrying `result`. `id` is the request's, echoed unchanged.
    #[must_use]
    pub fn result(id: Value, result: Value) -> Self {
        Outgoing::Result {
            jsonrpc: JSONRPC,
            id,
            result,
        }
    }

    /// An error response. `id` is [`Value::Null`] when the request was too
    /// malformed to read one out of, as JSON-RPC requires.
    #[must_use]
    pub fn error(id: Value, code: ErrorCode, message: impl Into<String>) -> Self {
        Outgoing::Failure {
            jsonrpc: JSONRPC,
            id,
            error: RpcError {
                code: code.code(),
                message: message.into(),
                data: None,
            },
        }
    }

    /// A `BundleFailed` error response carrying a thrown JS value, split the way
    /// `appError` splits one: the value as text, and its frames beside it.
    #[must_use]
    pub fn thrown(id: Value, thrown: &EngineError) -> Self {
        Outgoing::Failure {
            jsonrpc: JSONRPC,
            id,
            error: RpcError {
                code: ErrorCode::BundleFailed.code(),
                message: thrown.message().to_owned(),
                data: Some(ErrorData {
                    stack: thrown.stack().map(str::to_owned),
                }),
            },
        }
    }

    /// The notification reporting a failure inside the running app. Nothing
    /// asked for it, so it answers no `id`.
    #[must_use]
    pub fn app_error(thrown: &EngineError) -> Self {
        Outgoing::notification(
            "appError",
            serde_json::json!({
                "message": thrown.message(),
                "stack": thrown.stack(),
            }),
        )
    }

    /// The notification the host sends once the window is open. The first
    /// bundle's top-level `await` has settled, or two seconds have passed
    /// with it pending, unless the app reported a failed load.
    #[must_use]
    pub fn ready() -> Self {
        Outgoing::notification("ready", serde_json::json!({ "protocol": PROTOCOL_VERSION }))
    }
}

/// Keeps an explicit `"id": null` distinct from an absent one. serde maps
/// both to `None` by default, which would turn a request JSON-RPC merely
/// discourages into a notification and leave its client waiting forever.
fn present_id<'de, D>(deserializer: D) -> Result<Option<Value>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Value::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
struct RawCall {
    jsonrpc: String,
    #[serde(default, deserialize_with = "present_id")]
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Option<Value>,
}

/// Decodes one line of stdin. `method` is read as plain text first and only
/// then matched against [`Method`]'s known names, since serde's
/// `#[serde(other)]` catch-all can't carry the unmatched name and `params`
/// along with it, and a relayed notification needs both.
///
/// # Errors
///
/// Returns the code and message to answer with for a line that isn't a JSON
/// object, or is one this host can't read a call out of. Report it and keep
/// reading. A line the host can't use is never a reason to exit.
pub fn decode(line: &str) -> Result<Incoming, (ErrorCode, String)> {
    if line.trim().is_empty() {
        return Ok(Incoming::Empty);
    }

    let value: Value =
        serde_json::from_str(line).map_err(|err| (ErrorCode::ParseError, err.to_string()))?;

    // serde reads a struct out of a sequence too, so without this check
    // `["2.0", 1, "reload"]` decodes as a reload call.
    if !value.is_object() {
        return Err((
            ErrorCode::InvalidRequest,
            "expected a JSON object".to_owned(),
        ));
    }

    let call: RawCall = serde_json::from_value(value)
        .map_err(|err| (ErrorCode::InvalidRequest, err.to_string()))?;
    if call.jsonrpc != JSONRPC {
        return Err((
            ErrorCode::InvalidRequest,
            format!("unsupported jsonrpc version: {}", call.jsonrpc),
        ));
    }
    if let Some(id) = &call.id
        && !matches!(id, Value::Null | Value::String(_) | Value::Number(_))
    {
        return Err((
            ErrorCode::InvalidRequest,
            "id must be a string, a number, or null".to_owned(),
        ));
    }

    Ok(match Method::named(&call.method) {
        Some(method) => Incoming::Call {
            id: call.id,
            method,
            #[cfg(any(test, feature = "automation"))]
            params: call.params,
        },
        None => Incoming::Unrecognized {
            id: call.id,
            method: call.method,
            params: call.params,
        },
    })
}

/// Encodes one message as the line to write, newline excluded.
///
/// # Errors
///
/// Returns an error if `message` fails to serialize.
pub fn encode(message: &Outgoing) -> serde_json::Result<String> {
    serde_json::to_string(message)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use rstest::rstest;
    use serde_json::json;

    fn call(line: &str) -> Incoming {
        decode(line).unwrap()
    }

    #[test]
    fn a_request_with_an_id_decodes_to_a_call_with_that_id() {
        let decoded = call(r#"{"jsonrpc":"2.0","id":1,"method":"reload"}"#);
        assert_eq!(
            decoded,
            Incoming::Call {
                id: Some(json!(1)),
                method: Method::Reload,
                params: None,
            }
        );
    }

    #[test]
    fn a_notification_decodes_with_no_id() {
        let decoded = call(r#"{"jsonrpc":"2.0","method":"shutdown"}"#);
        assert_eq!(
            decoded,
            Incoming::Call {
                id: None,
                method: Method::Shutdown,
                params: None,
            }
        );
    }

    #[test]
    fn a_null_id_stays_distinct_from_an_absent_one() {
        let decoded = call(r#"{"jsonrpc":"2.0","id":null,"method":"reload"}"#);
        assert_eq!(
            decoded,
            Incoming::Call {
                id: Some(Value::Null),
                method: Method::Reload,
                params: None,
            }
        );
    }

    #[test]
    fn an_unknown_method_decodes_rather_than_failing() {
        let decoded = call(r#"{"jsonrpc":"2.0","id":1,"method":"testEvent","params":{"a":1}}"#);
        assert_eq!(
            decoded,
            Incoming::Unrecognized {
                id: Some(json!(1)),
                method: "testEvent".to_owned(),
                params: Some(json!({"a": 1})),
            }
        );
    }

    #[test]
    fn an_unknown_notification_keeps_its_params_for_relaying() {
        let decoded = call(r#"{"jsonrpc":"2.0","method":"testEvent","params":{"a":1}}"#);
        assert_eq!(
            decoded,
            Incoming::Unrecognized {
                id: None,
                method: "testEvent".to_owned(),
                params: Some(json!({"a": 1})),
            }
        );
    }

    #[test]
    fn an_unknown_method_with_no_params_decodes_with_none() {
        let decoded = call(r#"{"jsonrpc":"2.0","method":"testEvent"}"#);
        assert_eq!(
            decoded,
            Incoming::Unrecognized {
                id: None,
                method: "testEvent".to_owned(),
                params: None,
            }
        );
    }

    #[rstest]
    #[case::click(
        r#"{"jsonrpc":"2.0","id":1,"method":"click","params":{"node":3}}"#,
        Automation::Click,
        Some(json!({"node": 3}))
    )]
    #[case::snapshot(
        r#"{"jsonrpc":"2.0","id":1,"method":"snapshot"}"#,
        Automation::Snapshot,
        None
    )]
    #[case::wait_idle(
        r#"{"jsonrpc":"2.0","id":1,"method":"waitIdle"}"#,
        Automation::WaitIdle,
        None
    )]
    #[case::type_text(
        r#"{"jsonrpc":"2.0","id":1,"method":"type","params":{"steps":[{"kind":"unmark"}]}}"#,
        Automation::Type,
        Some(json!({"steps": [{"kind": "unmark"}]}))
    )]
    #[case::select(
        r#"{"jsonrpc":"2.0","id":1,"method":"select","params":{"node":3,"option":4}}"#,
        Automation::Select,
        Some(json!({"node": 3, "option": 4}))
    )]
    fn an_automation_method_decodes_to_a_call_with_its_params(
        #[case] line: &str,
        #[case] request: Automation,
        #[case] params: Option<Value>,
    ) {
        assert_eq!(
            call(line),
            Incoming::Call {
                id: Some(json!(1)),
                method: Method::Automation(request),
                params,
            }
        );
    }

    #[test]
    fn a_blank_line_decodes_as_empty() {
        assert_eq!(call(""), Incoming::Empty);
        assert_eq!(call("   \t "), Incoming::Empty);
    }

    #[rstest]
    #[case::unclosed_object(r"{")]
    #[case::missing_value(r#"{"jsonrpc":}"#)]
    #[case::stray_comma("{,}")]
    fn only_broken_json_syntax_is_a_parse_error(#[case] line: &str) {
        let (code, _) = decode(line).unwrap_err();
        assert_eq!(code, ErrorCode::ParseError, "{line}");
    }

    #[rstest]
    #[case::array(r#"["2.0",1,"reload"]"#)]
    #[case::string(r#""reload""#)]
    #[case::number("7")]
    #[case::null("null")]
    #[case::no_version(r#"{"id":1,"method":"reload"}"#)]
    #[case::wrong_version(r#"{"jsonrpc":"1.0","id":1,"method":"reload"}"#)]
    #[case::no_method(r#"{"jsonrpc":"2.0","id":1}"#)]
    #[case::object_id(r#"{"jsonrpc":"2.0","id":{"n":1},"method":"reload"}"#)]
    #[case::array_id(r#"{"jsonrpc":"2.0","id":[1],"method":"reload"}"#)]
    fn json_that_parses_but_is_no_request_is_an_invalid_request(#[case] line: &str) {
        let (code, _) = decode(line).unwrap_err();
        assert_eq!(code, ErrorCode::InvalidRequest, "{line}");
    }

    #[test]
    fn the_documented_messages_encode_to_their_shapes() {
        let result = encode(&Outgoing::result(json!(1), json!(null))).unwrap();
        assert_eq!(result, r#"{"jsonrpc":"2.0","id":1,"result":null}"#);

        let failure = encode(&Outgoing::error(
            Value::Null,
            ErrorCode::ParseError,
            "bad line",
        ))
        .unwrap();
        assert_eq!(
            failure,
            r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"bad line"}}"#
        );

        let valued = encode(&Outgoing::result(json!(2), json!({"a": 1}))).unwrap();
        assert_eq!(valued, r#"{"jsonrpc":"2.0","id":2,"result":{"a":1}}"#);

        let ready = encode(&Outgoing::ready()).unwrap();
        assert_eq!(
            ready,
            r#"{"jsonrpc":"2.0","method":"ready","params":{"protocol":0}}"#
        );
    }

    #[test]
    fn an_internal_error_encodes_with_a_null_id() {
        let encoded = encode(&Outgoing::error(
            Value::Null,
            ErrorCode::InternalError,
            "panicked at src/app.rs:1:1:\nboom",
        ))
        .unwrap();

        let decoded: Value = serde_json::from_str(&encoded).unwrap();
        assert!(decoded["id"].is_null());
        assert_eq!(decoded["error"]["code"], -32603);
        assert_eq!(
            decoded["error"]["message"],
            "panicked at src/app.rs:1:1:\nboom"
        );
    }

    #[test]
    fn a_notification_carries_whatever_method_name_it_is_given() {
        let encoded = encode(&Outgoing::notification("testEvent", json!({"a": 1}))).unwrap();
        assert_eq!(
            encoded,
            r#"{"jsonrpc":"2.0","method":"testEvent","params":{"a":1}}"#
        );
    }

    /// A real `EngineError`, since only the engine can produce one.
    fn thrown_by(source: &str) -> EngineError {
        let engine = inca_jsenv::Engine::new().unwrap();
        engine.eval::<()>(source).unwrap_err()
    }

    #[test]
    fn a_thrown_value_keeps_its_stack_beside_its_message() {
        let err = thrown_by("throw new Error('bad edit');");

        let encoded = encode(&Outgoing::thrown(json!(5), &err)).unwrap();

        let decoded: Value = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded["error"]["code"], -32000);
        assert_eq!(decoded["error"]["message"], "Error: bad edit");
        assert!(
            decoded["error"]["data"]["stack"]
                .as_str()
                .unwrap()
                .contains("at ")
        );
    }

    #[test]
    fn a_thrown_non_error_reports_a_null_stack() {
        let err = thrown_by("throw 'just a string';");

        let encoded = encode(&Outgoing::thrown(Value::Null, &err)).unwrap();

        let decoded: Value = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded["error"]["message"], "just a string");
        assert!(decoded["error"]["data"]["stack"].is_null());
    }

    #[test]
    fn an_app_error_answers_no_id() {
        let err = thrown_by("throw new Error('boom');");

        let encoded = encode(&Outgoing::app_error(&err)).unwrap();

        let decoded: Value = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded["method"], "appError");
        assert!(decoded.get("id").is_none(), "nothing asked for it");
        assert_eq!(decoded["params"]["message"], "Error: boom");
        assert!(decoded["params"]["stack"].is_string());
    }

    #[test]
    fn every_encoded_message_is_one_line() {
        let messages = [
            Outgoing::ready(),
            Outgoing::result(json!(1), json!(null)),
            Outgoing::error(json!(1), ErrorCode::BundleFailed, "a\nb"),
        ];
        for message in messages {
            assert!(!encode(&message).unwrap().contains('\n'));
        }
    }
}
