// tauri-plugin-automation-native: JavaScript bridge for eval result callbacks.
// Provides __AUTOMATION_NATIVE__.resolve(id, value) which sends results back
// to the Rust HTTP server thread via Tauri IPC.

(function () {
  "use strict";

  function resolve(id, result) {
    window.__TAURI_INTERNALS__.invoke("plugin:automation-native|resolve", {
      id: id,
      result:
        result instanceof Error
          ? {
              error: result.name,
              message: result.message,
              stacktrace: result.stack || "",
            }
          : result,
    });
  }

  Object.defineProperty(window, "__AUTOMATION_NATIVE__", {
    value: Object.freeze({ resolve: resolve }),
    writable: false,
    configurable: false,
  });
})();
