Object.freeze(Object.prototype);
// The line above runs first, before anything else in the page: this script runs before the app's
// module, whose first import (src/lib/freeze.ts) freezes Object.prototype too, and no script may
// run in the app's pages before that freeze. A test in src-tauri/src/commands.rs pins it.
//
// Sets the theme chosen in the app (Settings → General, kept by src/lib/theme.ts under "theme")
// on <html> before the first paint, so the startup splash and the app's first frame are in the
// chosen colours, not the system's (R3-27). A classic script in index.html's <head>: it runs
// before <body> is drawn. It is a file of the app's own because the CSP (script-src 'self')
// allows no inline script. If it fails, the app sets the same attribute once its own script runs.
(function () {
  try {
    var choice = window.localStorage.getItem("theme");
    if (choice === "light" || choice === "dark") document.documentElement.setAttribute("data-theme", choice);
  } catch (e) {
    // Storage can be unavailable: the system's colours until the app has loaded.
  }
  try {
    var size = window.localStorage.getItem("textSize");
    if (size === "90" || size === "100" || size === "110" || size === "125" || size === "150") {
      document.documentElement.style.fontSize = size + "%";
    }
  } catch (e) {
    // Storage can be unavailable: the default text size until the app has loaded.
  }
})();
