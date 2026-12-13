//! A chart as a PNG file: its SVG document is drawn on a canvas at twice its
//! size and handed to the browser as a download. Everything happens in the
//! page: the picture is read from a `data:` address, nothing is sent
//! anywhere.

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{spawn_local, JsFuture};

fn document() -> Result<web_sys::Document, JsValue> {
    web_sys::window().and_then(|w| w.document()).ok_or_else(|| JsValue::from_str("no document"))
}

/// An SVG document as a PNG, at twice its size in CSS pixels.
async fn svg_to_png(svg: &str, w: f64, h: f64) -> Result<web_sys::Blob, JsValue> {
    let document = document()?;
    let image = web_sys::HtmlImageElement::new()?;
    let encoded: String = js_sys::encode_uri_component(svg).into();
    image.set_src(&format!("data:image/svg+xml;charset=utf-8,{encoded}"));
    JsFuture::from(image.decode()).await?;

    let scale = 2.0;
    let canvas = document.create_element("canvas")?.dyn_into::<web_sys::HtmlCanvasElement>()?;
    canvas.set_width((w * scale) as u32);
    canvas.set_height((h * scale) as u32);
    let ctx = canvas.get_context("2d")?.ok_or_else(|| JsValue::from_str("no 2d context"))?.dyn_into::<web_sys::CanvasRenderingContext2d>()?;
    ctx.scale(scale, scale)?;
    ctx.draw_image_with_html_image_element_and_dw_and_dh(&image, 0.0, 0.0, w, h)?;

    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        let callback = Closure::once_into_js(move |blob: JsValue| {
            let _ = resolve.call1(&JsValue::NULL, &blob);
        });
        let _ = canvas.to_blob_with_type(callback.unchecked_ref(), "image/png");
    });
    JsFuture::from(promise).await?.dyn_into::<web_sys::Blob>().map_err(|_| JsValue::from_str("the canvas gave no picture"))
}

/// Hand a file to the browser as a download. The address of the file is not
/// taken back at once: the click only schedules the download.
fn download(blob: &web_sys::Blob, filename: &str) -> Result<(), JsValue> {
    let url = web_sys::Url::create_object_url_with_blob(blob)?;
    let anchor = document()?.create_element("a")?.dyn_into::<web_sys::HtmlAnchorElement>()?;
    anchor.set_href(&url);
    anchor.set_download(filename);
    anchor.click();
    Ok(())
}

/// Save an SVG document as a PNG file. `window.gmvExported` then holds the
/// file's name and size, for test drivers.
pub fn save_png(svg: String, w: f64, h: f64, filename: String) {
    spawn_local(async move {
        let result: Result<(), JsValue> = async {
            let blob = svg_to_png(&svg, w, h).await?;
            download(&blob, &filename)?;
            if let Some(window) = web_sys::window() {
                let note = format!("{filename}: {} bytes, {} x {} px", blob.size(), (w * 2.0) as u32, (h * 2.0) as u32);
                let _ = js_sys::Reflect::set(&window, &JsValue::from_str("gmvExported"), &JsValue::from_str(&note));
            }
            Ok(())
        }
        .await;
        if let Err(e) = result {
            web_sys::console::error_1(&JsValue::from_str(&format!("the chart could not be saved: {e:?}")));
        }
    });
}
