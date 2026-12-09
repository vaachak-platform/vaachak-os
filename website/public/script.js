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
    mr: { chapter: "प्रकरण पहिले", text: "पुस्तकाने तुमच्या फोनशी स्पर्धा करू नये. वाचक पान शांत ठेवतो: ना फीड, ना सूचना, फक्त तुम्ही आणि तुमचे वाक्य." },
    gu: { chapter: "પહેલું પ્રકરણ", text: "પુસ્તકે તમારા ફોન સાથે હરીફાઈ ન કરવી જોઈએ. વાચક પાનું શાંત રાખે છે: કોઈ ફીડ નહીં, કોઈ સૂચના નહીં, ફક્ત તમે અને તમારું વાક્ય." },
    bn: { chapter: "প্রথম অধ্যায়", text: "বই আপনার ফোনের সঙ্গে প্রতিযোগিতা করবে না। বাচক পাতাটিকে শান্ত রাখে: কোনো ফিড নেই, কোনো বিজ্ঞপ্তি নেই, শুধু আপনি আর আপনার বাক্য।" },
    pa: { chapter: "ਪਹਿਲਾ ਅਧਿਆਇ", text: "ਕਿਤਾਬ ਨੂੰ ਤੁਹਾਡੇ ਫ਼ੋਨ ਨਾਲ ਮੁਕਾਬਲਾ ਨਹੀਂ ਕਰਨਾ ਚਾਹੀਦਾ। ਵਾਚਕ ਪੰਨੇ ਨੂੰ ਸ਼ਾਂਤ ਰੱਖਦਾ ਹੈ: ਨਾ ਕੋਈ ਫ਼ੀਡ, ਨਾ ਕੋਈ ਸੂਚਨਾ, ਬੱਸ ਤੁਸੀਂ ਅਤੇ ਤੁਹਾਡਾ ਵਾਕ।" },
    or: { chapter: "ପ୍ରଥମ ଅଧ୍ୟାୟ", text: "ବହି ଆପଣଙ୍କ ଫୋନ୍ ସହ ପ୍ରତିଯୋଗିତା କରିବା ଉଚିତ ନୁହେଁ। ବାଚକ ପୃଷ୍ଠାକୁ ଶାନ୍ତ ରଖେ: କୌଣସି ଫିଡ୍ ନାହିଁ, କୌଣସି ସୂଚନା ନାହିଁ, କେବଳ ଆପଣ ଓ ଆପଣଙ୍କ ବାକ୍ୟ।" },
    ta: { chapter: "முதல் அத்தியாயம்", text: "புத்தகம் உங்கள் தொலைபேசியுடன் போட்டியிடக் கூடாது. வாசக் பக்கத்தை அமைதியாக வைக்கிறது: ஊட்டம் இல்லை, அறிவிப்பு இல்லை, நீங்களும் உங்கள் வாக்கியமும் மட்டுமே." },
    te: { chapter: "మొదటి అధ్యాయం", text: "పుస్తకం మీ ఫోన్‌తో పోటీ పడకూడదు. వాచక్ పేజీని ప్రశాంతంగా ఉంచుతుంది: ఫీడ్ లేదు, నోటిఫికేషన్ లేదు, మీరు మరియు మీ వాక్యం మాత్రమే." },
    kn: { chapter: "ಮೊದಲ ಅಧ್ಯಾಯ", text: "ಪುಸ್ತಕವು ನಿಮ್ಮ ಫೋನ್‌ನೊಂದಿಗೆ ಸ್ಪರ್ಧಿಸಬಾರದು. ವಾಚಕ ಪುಟವನ್ನು ಶಾಂತವಾಗಿ ಇಡುತ್ತದೆ: ಫೀಡ್ ಇಲ್ಲ, ಸೂಚನೆ ಇಲ್ಲ, ನೀವು ಮತ್ತು ನಿಮ್ಮ ವಾಕ್ಯ ಮಾತ್ರ." },
    ml: { chapter: "ഒന്നാം അധ്യായം", text: "പുസ്തകം നിങ്ങളുടെ ഫോണുമായി മത്സരിക്കരുത്. വാചക് പേജിനെ ശാന്തമായി സൂക്ഷിക്കുന്നു: ഫീഡില്ല, അറിയിപ്പില്ല, നിങ്ങളും നിങ്ങളുടെ വാക്യവും മാത്രം." },
    sat: { chapter: "ᱥᱟᱱᱛᱟᱲᱤ", text: "ᱡᱚᱦᱟᱨ", note: "Santali in Ol Chiki: a greeting. A fuller sample is welcome." },
    mni: { chapter: "ꯃꯩꯇꯩꯂꯣꯟ", text: "ꯈꯨꯔꯨꯝꯖꯔꯤ", note: "Manipuri in Meetei Mayek: a greeting. A fuller sample is welcome." }
  };
  var page = document.getElementById("page");
  var text = document.getElementById("sample");
  var chapter = document.getElementById("chapter");
  var size = 1.25;

  var pg = document.getElementById("pg");
  function setLang(l) {
    var smp = samples[l] || samples.en;
    text.textContent = smp.text;
    text.setAttribute("lang", l);
    chapter.textContent = smp.chapter;
    chapter.setAttribute("lang", l);
    pg.textContent = smp.note || "Sample text written for this preview";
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
  var langPick = document.getElementById("lang");
  langPick.addEventListener("change", function () { setLang(langPick.value); });
  function applySize() { page.style.setProperty("--size", size + "rem"); }
  document.getElementById("larger").addEventListener("click", function () { size = Math.min(1.85, size + 0.15); applySize(); });
  document.getElementById("smaller").addEventListener("click", function () { size = Math.max(0.95, size - 0.15); applySize(); });
  setLang(langPick.value || "en");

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
