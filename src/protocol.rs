use crate::adapters::Adapter;
use serde_json::{Value, json};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Phase {
    #[default]
    New,
    AwaitAck,
    Online,
}

pub fn dispatch(phase: &mut Phase, data: &str, net: &Adapter, display: &str) -> Option<Value> {
    let m = match serde_json::from_str::<Value>(data) {
        Ok(m) => m,
        Err(_) => return Some(fault(Value::Null, -32700, "Invalid JSON")),
    };
    let id = m["id"].clone();
    let Some(method) = m["method"].as_str() else {
        return Some(fault(id, -32600, "Expected method"));
    };
    if method == "initialized" && id.is_null() && *phase == Phase::AwaitAck {
        *phase = Phase::Online;
        return None;
    }
    if !id.is_i64() && !id.is_string() {
        return Some(fault(Value::Null, -32600, "Expected an id"));
    }
    let result = match method {
        "initialize" if *phase == Phase::New => {
            if !m["params"]["clientInfo"]["name"].is_string() {
                return Some(fault(id, -32602, "Missing clientInfo.name"));
            }
            *phase = Phase::AwaitAck;
            json!({"userAgent":concat!("codex-box-pc/",env!("CARGO_PKG_VERSION")),"platformFamily":"windows","platformOs":"windows",
                "codexBox":{"os":"Windows","display":display,"codex":false,"name":crate::host::computer_name(),"codexRunning":crate::codex::running(),
                  "desktop":"jpeg-v1","controls":["keys","normal","displayOff","privacyScreen","lock","shutdown"],"displayMode":crate::privacy::current(),"restoreOnDisconnect":false,"retained":true,"hardware":crate::host::info(),"ipv4":net.ip,"mac":net.mac,
                  "connection":"wss","version":env!("CARGO_PKG_VERSION")}})
        }
        "initialize" => return Some(fault(id, -32600, "Already initialized")),
        _ if *phase != Phase::Online => return Some(fault(id, -32002, "Not initialized")),
        "box/status" => crate::codex::status(m["params"]["identity"] == true),
        "box/ping" => json!({"ok":true}),
        "box/network" => json!({"ipv4":net.ip,"mac":net.mac,"prefix":net.prefix}),
        _ => {
            return Some(fault(
                id,
                -32601,
                "Unsupported by this version of Codex Box",
            ));
        }
    };
    Some(json!({"id":id,"result":result}))
}

fn fault(id: Value, code: i32, msg: &str) -> Value {
    json!({"id":id,"error":{"code":code,"message":msg}})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_164() {
        let mut p = Phase::New;
        let net = crate::adapters::sample();
        let mut send = |d: &str| dispatch(&mut p, d, &net, "1920 × 1080");
        let first=send(r#"{"id":1,"method":"initialize","params":{"clientInfo":{"name":"codex_box","title":"Codex Box","version":"1.6.4"},"capabilities":{"experimentalApi":true}}}"#).unwrap();
        assert_eq!(first["result"]["codexBox"]["mac"], net.mac);
        assert_eq!(first["result"]["codexBox"]["codex"], false);
        assert!(
            !first["result"]["codexBox"]["name"]
                .as_str()
                .unwrap()
                .is_empty()
        );
        assert!(send(r#"{"method":"initialized"}"#).is_none());
        let status = send(r#"{"method":"box/status","id":4}"#).unwrap();
        assert_eq!(status["result"].as_object().unwrap().len(), 1);
        assert!(
            status["result"]["codexRunning"].is_boolean()
                || status["result"]["codexRunning"].is_null()
        );
        for op in ["box/control", "turn/start", "fs/readFile", "account/read"] {
            assert_eq!(
                send(&format!(r#"{{"method":"{op}","id":22}}"#)).unwrap()["error"]["code"],
                -32601
            );
        }
        assert_eq!(p, Phase::Online);
    }
    #[test]
    fn no_early_ack() {
        let mut p = Phase::New;
        for t in [
            "not-json",
            r#"{"method":"initialized"}"#,
            r#"{"method":"box/network","id":0}"#,
        ] {
            assert!(
                dispatch(&mut p, t, &crate::adapters::sample(), "").unwrap()["error"].is_object()
            );
            assert_eq!(p, Phase::New);
        }
    }
}
