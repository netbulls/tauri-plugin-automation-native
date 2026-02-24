use tauri::Runtime;

// ── macOS: native WKWebView.takeSnapshot ─────────────────────────────

#[cfg(target_os = "macos")]
pub fn take_screenshot<R: Runtime>(window: &tauri::WebviewWindow<R>) -> Result<Vec<u8>, String> {
    let (tx, rx) = std::sync::mpsc::channel::<Result<Vec<u8>, String>>();

    window
        .with_webview(move |platform_webview| {
            unsafe {
                let wk_webview: cocoa::base::id = platform_webview.inner() as cocoa::base::id;

                let block = block::ConcreteBlock::new(
                    move |ns_image: cocoa::base::id, ns_error: cocoa::base::id| {
                        if ns_image == cocoa::base::nil {
                            let desc: cocoa::base::id =
                                objc::msg_send![ns_error, localizedDescription];
                            let cstr: *const std::os::raw::c_char =
                                objc::msg_send![desc, UTF8String];
                            let msg = if cstr.is_null() {
                                "takeSnapshot failed".to_string()
                            } else {
                                std::ffi::CStr::from_ptr(cstr)
                                    .to_string_lossy()
                                    .into_owned()
                            };
                            let _ = tx.send(Err(msg));
                            return;
                        }

                        // NSImage → TIFF → NSBitmapImageRep → PNG
                        let tiff_data: cocoa::base::id =
                            objc::msg_send![ns_image, TIFFRepresentation];
                        if tiff_data == cocoa::base::nil {
                            let _ = tx.send(Err("TIFFRepresentation nil".into()));
                            return;
                        }

                        let alloc: cocoa::base::id =
                            objc::msg_send![objc::class!(NSBitmapImageRep), alloc];
                        let bitmap_rep: cocoa::base::id =
                            objc::msg_send![alloc, initWithData: tiff_data];
                        if bitmap_rep == cocoa::base::nil {
                            let _ = tx.send(Err("NSBitmapImageRep nil".into()));
                            return;
                        }

                        let png_type: u64 = 4; // NSBitmapImageFileTypePNG
                        let empty_dict: cocoa::base::id =
                            objc::msg_send![objc::class!(NSDictionary), dictionary];
                        let png_data: cocoa::base::id = objc::msg_send![
                            bitmap_rep,
                            representationUsingType: png_type
                            properties: empty_dict
                        ];

                        if png_data == cocoa::base::nil {
                            let _: () = objc::msg_send![bitmap_rep, release];
                            let _ = tx.send(Err("PNG conversion nil".into()));
                            return;
                        }

                        let length: usize = objc::msg_send![png_data, length];
                        let bytes_ptr: *const u8 = objc::msg_send![png_data, bytes];
                        let png_bytes =
                            std::slice::from_raw_parts(bytes_ptr, length).to_vec();
                        let _: () = objc::msg_send![bitmap_rep, release];
                        let _ = tx.send(Ok(png_bytes));
                    },
                );
                let block = block.copy();

                let _: () = objc::msg_send![
                    wk_webview,
                    takeSnapshotWithConfiguration: cocoa::base::nil
                    completionHandler: &*block
                ];
            }
        })
        .map_err(|e| format!("with_webview: {e}"))?;

    rx.recv_timeout(std::time::Duration::from_secs(10))
        .map_err(|e| format!("snapshot timeout: {e}"))?
}

// ── Non-macOS: stub that returns an error ────────────────────────────

#[cfg(not(target_os = "macos"))]
pub fn take_screenshot<R: Runtime>(_window: &tauri::WebviewWindow<R>) -> Result<Vec<u8>, String> {
    Err("Native screenshots are only supported on macOS (WKWebView.takeSnapshot). \
         On other platforms, use the WebDriver screenshot endpoint instead."
        .into())
}
