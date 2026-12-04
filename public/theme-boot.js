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
})();
