/* Live data for Bot-made pages (MIT). Load it, then draw in MB.live(function (data) { ... }).
   The function runs at once with the latest data the app has, and again every time it changes.
   The page stays sandboxed: it never calls the network; the app hands it the data with postMessage.
   Opened outside the app, nothing arrives and the page keeps the numbers written in the file. */
(function () {
  var subs = [], last = null;
  var MB = (window.MB = window.MB || {});
  function fire(m, fns) {
    for (var i = 0; i < fns.length; i++) {
      try { fns[i](m.data, m); } catch (e) { if (window.console) console.error(e); }
    }
  }
  MB.live = function (fn) {
    if (typeof fn !== "function") return;
    subs.push(fn);
    if (last) fire(last, [fn]);
  };
  window.addEventListener("message", function (e) {
    if (e.source !== window.parent) return;
    var m = e.data;
    if (!m || m.mb !== "live" || m.data === undefined || m.data === null) return;
    if (last && m.seq && last.seq && m.seq < last.seq) return; // older than what the page shows
    last = m;
    fire(m, subs);
  });
  if (window.parent !== window) {
    try { window.parent.postMessage({ mb: "ready" }, "*"); } catch (e) {}
  }
})();
