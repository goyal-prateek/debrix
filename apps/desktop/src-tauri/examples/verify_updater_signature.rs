use base64::Engine;
use minisign_verify::{PublicKey, Signature};
use serde_json::Value;
use std::env;
use std::fs;
use std::path::Path;

fn decode_tauri_value(value: &str) -> Result<String, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(value.trim())
        .map_err(|_| "invalid Tauri base64 value".to_string())?;
    String::from_utf8(bytes).map_err(|_| "Tauri value is not UTF-8".to_string())
}

fn run() -> Result<(), String> {
    let arguments = env::args().skip(1).collect::<Vec<_>>();
    if arguments.len() != 3 {
        return Err(
            "usage: verify_updater_signature <archive> <signature> <tauri-config>".to_string(),
        );
    }
    let archive = fs::read(&arguments[0]).map_err(|_| "could not read archive".to_string())?;
    let encoded_signature =
        fs::read_to_string(&arguments[1]).map_err(|_| "could not read signature".to_string())?;
    let config: Value = serde_json::from_slice(
        &fs::read(&arguments[2]).map_err(|_| "could not read Tauri config".to_string())?,
    )
    .map_err(|_| "invalid Tauri config".to_string())?;
    let encoded_public_key = config
        .pointer("/plugins/updater/pubkey")
        .and_then(Value::as_str)
        .ok_or_else(|| "Tauri updater public key is missing".to_string())?;

    let public_key = PublicKey::decode(&decode_tauri_value(encoded_public_key)?)
        .map_err(|_| "invalid updater public key".to_string())?;
    let signature = Signature::decode(&decode_tauri_value(&encoded_signature)?)
        .map_err(|_| "invalid updater signature".to_string())?;
    public_key
        .verify(&archive, &signature, true)
        .map_err(|_| "updater signature verification failed".to_string())?;
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
    println!(
        "Updater signature verified for {}",
        Path::new(&env::args().nth(1).unwrap_or_default())
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("archive")
    );
}
