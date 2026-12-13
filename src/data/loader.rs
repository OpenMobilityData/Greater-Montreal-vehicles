//! Fetching the files of `data/`, from the page's own origin only (the paths
//! are relative to the page: the app works under any address).

use serde::de::DeserializeOwned;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{Request, RequestCredentials, RequestInit, RequestMode, Response};

pub const VALUES: &str = "data/values.json";
pub const OUTLINES: &str = "data/outlines.json";
pub const OUTLINES_FINE: &str = "data/outlines_fine.json";
pub const HIGHWAYS: &str = "data/highways.json";
pub const MARKERS: &str = "data/markers.json";
pub const GRID: &str = "data/grid.bin.gz";
/// The main roads and the place names: fetched on zooming in.
pub const ROADS: &str = "data/roads.json";
/// The model after 2025: fetched only when its mode is switched on.
pub const MODEL: &str = "data/model_2026_2066.bin.gz";

fn js_error(e: JsValue) -> String {
    e.as_string().or_else(|| js_sys::Error::from(e).message().as_string()).unwrap_or_else(|| "error".into())
}

/// The bytes of a file of the page's own origin.
pub async fn fetch_bytes(path: &str) -> Result<Vec<u8>, String> {
    let window = web_sys::window().ok_or("no window")?;
    let init = RequestInit::new();
    init.set_method("GET");
    init.set_mode(RequestMode::SameOrigin);
    init.set_credentials(RequestCredentials::SameOrigin);
    let request = Request::new_with_str_and_init(path, &init).map_err(js_error)?;
    let response = JsFuture::from(window.fetch_with_request(&request)).await.map_err(js_error)?;
    let response: Response = response.dyn_into().map_err(|_| "not a response".to_string())?;
    if !response.ok() {
        return Err(format!("{path}: HTTP {}", response.status()));
    }
    let buffer = JsFuture::from(response.array_buffer().map_err(js_error)?).await.map_err(js_error)?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// A JSON file of the page's own origin.
pub async fn fetch_json<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    let bytes = fetch_bytes(path).await?;
    serde_json::from_slice(&bytes).map_err(|e| format!("{path}: {e}"))
}

/// Milliseconds since the page started.
pub fn now_ms() -> f64 {
    web_sys::window().and_then(|w| w.performance()).map(|p| p.now()).unwrap_or(0.0)
}

/// Let the browser paint and handle input before the next heavy step.
pub async fn breathe() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 0);
        }
    });
    let _ = JsFuture::from(promise).await;
}
