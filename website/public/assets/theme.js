// Shared light/dark toggle for tool pages (same storage key as the home page).
(function () {
  var root = document.documentElement;
  try { var saved = localStorage.getItem("theme"); if (saved) root.setAttribute("data-theme", saved); } catch (e) {}
  var btn = document.getElementById("theme");
  if (btn) btn.addEventListener("click", function () {
    var next = (root.getAttribute("data-theme") || "light") === "dark" ? "light" : "dark";
    root.setAttribute("data-theme", next);
    try { localStorage.setItem("theme", next); } catch (e) {}
  });
  var yr = document.getElementById("yr");
  if (yr) yr.textContent = new Date().getFullYear();
})();
