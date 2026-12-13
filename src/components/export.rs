//! Pictures as PNG files, made in the page: nothing is sent anywhere.
//!
//! A chart: its SVG document is drawn on a canvas at twice its size and
//! handed to the browser as a download (the picture is read from a `data:`
//! address).
//!
//! A picture of the Map or of the Density view: the copy of the canvas taken
//! at the click (`MapHandle::snapshot`) with the caption document
//! (`crate::picture`) laid over it; saved as a file, or copied to the
//! clipboard. The clipboard exists only on a secure page (https, or
//! localhost); its call is made in the click itself, with a promise for the
//! picture (Safari accepts no other way).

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

// ---------------------------------------------------------------- a picture of the view

/// A picture of the view, ready to be put together: the copy of the canvas,
/// the caption document that goes over it, and where the copy goes in it.
pub struct Picture {
    /// The copy of the canvas, at its device pixels.
    pub view: web_sys::HtmlCanvasElement,
    /// The caption document, its size in CSS pixels, and the view's window in it.
    pub svg: String,
    pub w: f64,
    pub h: f64,
    pub window: crate::picture::Window,
    /// Pixels of the picture for a CSS pixel of the document.
    pub scale: f64,
    pub filename: String,
}

/// Put the picture together: a white sheet, the copy of the canvas in its
/// window, the caption document over the whole; as a PNG.
async fn picture_png(p: &Picture) -> Result<web_sys::Blob, JsValue> {
    let document = document()?;
    let image = web_sys::HtmlImageElement::new()?;
    let encoded: String = js_sys::encode_uri_component(&p.svg).into();
    image.set_src(&format!("data:image/svg+xml;charset=utf-8,{encoded}"));
    JsFuture::from(image.decode()).await?;

    let (pw, ph) = ((p.w * p.scale).round().max(1.0), (p.h * p.scale).round().max(1.0));
    let canvas = document.create_element("canvas")?.dyn_into::<web_sys::HtmlCanvasElement>()?;
    canvas.set_width(pw as u32);
    canvas.set_height(ph as u32);
    let ctx = canvas.get_context("2d")?.ok_or_else(|| JsValue::from_str("no 2d context"))?.dyn_into::<web_sys::CanvasRenderingContext2d>()?;
    ctx.set_fill_style_str("#ffffff");
    ctx.fill_rect(0.0, 0.0, pw, ph);
    let win = p.window;
    ctx.draw_image_with_html_canvas_element_and_dw_and_dh(&p.view, (win.x * p.scale).round(), (win.y * p.scale).round(), (win.w * p.scale).round(), (win.h * p.scale).round())?;
    ctx.draw_image_with_html_image_element_and_dw_and_dh(&image, 0.0, 0.0, pw, ph)?;

    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        let callback = Closure::once_into_js(move |blob: JsValue| {
            let _ = resolve.call1(&JsValue::NULL, &blob);
        });
        let _ = canvas.to_blob_with_type(callback.unchecked_ref(), "image/png");
    });
    let blob = JsFuture::from(promise).await?.dyn_into::<web_sys::Blob>().map_err(|_| JsValue::from_str("the canvas gave no picture"))?;
    // for test drivers: what the picture is
    if let Some(window) = web_sys::window() {
        let note = serde_json::json!({
            "file": p.filename, "bytes": blob.size(), "px": [pw, ph], "scale": p.scale,
            "window_px": [(win.x * p.scale).round(), (win.y * p.scale).round(), (win.w * p.scale).round(), (win.h * p.scale).round()],
        });
        let _ = js_sys::Reflect::set(&window, &JsValue::from_str("gmvPicture"), &JsValue::from_str(&note.to_string()));
    }
    Ok(blob)
}

/// Save the picture as a file. `done` is told whether it was.
pub fn save_picture(p: Picture, done: impl FnOnce(bool) + 'static) {
    spawn_local(async move {
        let result: Result<(), JsValue> = async {
            let blob = picture_png(&p).await?;
            download(&blob, &p.filename)
        }
        .await;
        if let Err(e) = &result {
            web_sys::console::error_1(&JsValue::from_str(&format!("the picture could not be saved: {e:?}")));
        }
        done(result.is_ok());
    });
}

/// Whether a picture can be copied to the clipboard here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clipboard {
    Available,
    /// The page is not a secure one (plain http): browsers give no clipboard.
    NotSecure,
    /// A secure page, but the browser cannot copy a picture.
    Missing,
}

fn clipboard_object() -> Option<JsValue> {
    let window = web_sys::window()?;
    let navigator = js_sys::Reflect::get(&window, &JsValue::from_str("navigator")).ok()?;
    let clipboard = js_sys::Reflect::get(&navigator, &JsValue::from_str("clipboard")).ok()?;
    (!clipboard.is_undefined() && !clipboard.is_null()).then_some(clipboard)
}

fn clipboard_item_class() -> Option<js_sys::Function> {
    let window = web_sys::window()?;
    js_sys::Reflect::get(&window, &JsValue::from_str("ClipboardItem")).ok()?.dyn_into::<js_sys::Function>().ok()
}

/// What the browser offers. `as_not_secure`: behave as on a page that is not
/// a secure one (the address's `?insecure=1`, for test drivers).
pub fn clipboard(as_not_secure: bool) -> Clipboard {
    let secure = web_sys::window().and_then(|w| js_sys::Reflect::get(&w, &JsValue::from_str("isSecureContext")).ok()).and_then(|v| v.as_bool()).unwrap_or(false);
    if as_not_secure || !secure {
        return Clipboard::NotSecure;
    }
    let write = clipboard_object().and_then(|c| js_sys::Reflect::get(&c, &JsValue::from_str("write")).ok()).is_some_and(|f| f.is_function());
    if write && clipboard_item_class().is_some() {
        Clipboard::Available
    } else {
        Clipboard::Missing
    }
}

/// Copy the picture to the clipboard. MUST be called in the click itself:
/// the clipboard is asked at once, with a promise for the picture, which is
/// put together afterwards. `done` is told whether the copy was made.
pub fn copy_picture(p: Picture, done: impl FnOnce(bool) + 'static) {
    let asked: Result<js_sys::Promise, JsValue> = (|| {
        let clipboard = clipboard_object().ok_or_else(|| JsValue::from_str("no clipboard"))?;
        let class = clipboard_item_class().ok_or_else(|| JsValue::from_str("no ClipboardItem"))?;
        let picture = wasm_bindgen_futures::future_to_promise(async move { picture_png(&p).await.map(JsValue::from) });
        let kinds = js_sys::Object::new();
        js_sys::Reflect::set(&kinds, &JsValue::from_str("image/png"), &picture)?;
        let item = js_sys::Reflect::construct(&class, &js_sys::Array::of1(&kinds))?;
        let write = js_sys::Reflect::get(&clipboard, &JsValue::from_str("write"))?.dyn_into::<js_sys::Function>()?;
        write.call1(&clipboard, &js_sys::Array::of1(&item))?.dyn_into::<js_sys::Promise>()
    })();
    spawn_local(async move {
        let result = match asked {
            Ok(promise) => JsFuture::from(promise).await.map(|_| ()),
            Err(e) => Err(e),
        };
        if let Err(e) = &result {
            web_sys::console::error_1(&JsValue::from_str(&format!("the picture could not be copied: {e:?}")));
        }
        if let Some(window) = web_sys::window() {
            let _ = js_sys::Reflect::set(&window, &JsValue::from_str("gmvCopied"), &JsValue::from_bool(result.is_ok()));
        }
        done(result.is_ok());
    });
}
