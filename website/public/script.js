(function () {
  var root = document.documentElement;
  try {
    var saved = localStorage.getItem("theme");
    if (saved) root.setAttribute("data-theme", saved);
  } catch (e) {}
  document.getElementById("theme").addEventListener("click", function () {
    var cur = root.getAttribute("data-theme") ||
      "light";
    var next = cur === "dark" ? "light" : "dark";
    root.setAttribute("data-theme", next);
    try { localStorage.setItem("theme", next); } catch (e) {}
  });
  document.getElementById("yr").textContent = new Date().getFullYear();

  // Reader preview
  var samples = {
    en: { chapter: "Chapter one", text: "A book should not compete with your phone. Vaachak keeps the page quiet: no feeds, no badges, no noise between you and the sentence you are reading." },
    hi: { chapter: "पहला अध्याय", text: "किताब को आपके फ़ोन से होड़ नहीं करनी चाहिए। वाचक पन्ने को शांत रखता है: न कोई फ़ीड, न कोई सूचना, बस आप और आपका वाक्य।" },
    gu: { chapter: "પહેલું પ્રકરણ", text: "પુસ્તકે તમારા ફોન સાથે હરીફાઈ ન કરવી જોઈએ. વાચક પાનું શાંત રાખે છે: કોઈ ફીડ નહીં, કોઈ સૂચના નહીં, ફક્ત તમે અને તમારું વાક્ય." }
  };
  var page = document.getElementById("page");
  var text = document.getElementById("sample");
  var chapter = document.getElementById("chapter");
  var size = 1.25;

  function setLang(l) {
    text.textContent = samples[l].text;
    text.setAttribute("lang", l);
    chapter.textContent = samples[l].chapter;
  }
  function radio(groupId, attr, onPick) {
    var group = document.getElementById(groupId);
    group.addEventListener("click", function (e) {
      var b = e.target.closest("button");
      if (!b) return;
      group.querySelectorAll("button").forEach(function (x) { x.setAttribute("aria-checked", x === b ? "true" : "false"); });
      onPick(b.getAttribute(attr));
    });
  }
  radio("mode", "data-mode", function (m) { page.setAttribute("data-mode", m); });
  radio("lang", "data-lang", setLang);
  function applySize() { page.style.setProperty("--size", size + "rem"); }
  document.getElementById("larger").addEventListener("click", function () { size = Math.min(1.85, size + 0.15); applySize(); });
  document.getElementById("smaller").addEventListener("click", function () { size = Math.max(0.95, size - 0.15); applySize(); });
  setLang("en");

  // Product filter
  var filter = document.getElementById("filter");
  var items = document.querySelectorAll("#products-list li");
  filter.addEventListener("click", function (e) {
    var b = e.target.closest("button");
    if (!b) return;
    filter.querySelectorAll("button").forEach(function (x) { x.classList.toggle("on", x === b); });
    var f = b.getAttribute("data-f");
    items.forEach(function (li) { li.hidden = f !== "all" && li.getAttribute("data-s") !== f; });
  });
})();
