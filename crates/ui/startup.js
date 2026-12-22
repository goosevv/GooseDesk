// Flight Path, scoped to this document's main window. Start after parsing the mark,
// without awaiting the Rust application, database, or update checks. No remote assets.
(() => {
    const cover = document.getElementById("goose-launch");
    const status = document.getElementById("goose-boot-state");
    if (!cover || !status || window.self !== window.top) { cover?.remove(); status?.remove(); return; }
    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    let pref = {}, lang = "ru", seen = false;
    try { pref = JSON.parse(localStorage.getItem("goosedesk.motion.v1") || "{}") || {}; } catch {}
    try { lang = localStorage.getItem("goosedesk.lang") || lang; } catch {}
    try {
        seen = sessionStorage.getItem("goosedesk.launch.shown") === "1";
        sessionStorage.setItem("goosedesk.launch.shown", "1");
    } catch {}
    const copy = ({
        ru: ["Открываем GooseDesk…", "Не удалось открыть GooseDesk.", "Повторить"],
        uk: ["Відкриваємо GooseDesk…", "Не вдалося відкрити GooseDesk.", "Повторити"],
        en: ["Opening GooseDesk…", "GooseDesk could not open.", "Retry"]
    })[lang] || ["Открываем GooseDesk…", "Не удалось открыть GooseDesk.", "Повторить"];
    const byId = id => document.getElementById("launch-" + id);
    const duration = pref.speed === "fast" ? 1040 : pref.speed === "slow" ? 1660 : 1340;
    const maxCover = 1950, started = performance.now();
    const els = { main:byId("main-stroke"), upper:byId("upper-stroke"), trace:byId("trace"),
        pose:byId("pose"), fill:byId("brush-area"), ink:byId("trace-area") };
    let raf = 0, hardTimer = 0, fadeTimer = 0, supportTimer = 0, closed = false, broken = false;
    let observer;
    const stopCoverListeners = () => {
        window.removeEventListener("keydown", firstKey, true);
        window.removeEventListener("focusin", onFocus, true);
        document.removeEventListener("visibilitychange", visibility);
        window.removeEventListener("pagehide", immediately);
        media.removeEventListener("change", preference);
        cover.removeEventListener("click", immediately);
    };
    function settleBoot() {
        if (!document.querySelector(".desk")) return;
        status.remove(); clearTimeout(supportTimer);
        window.removeEventListener("error", bootError, true);
        window.removeEventListener("unhandledrejection", bootError);
        if (closed) observer?.disconnect();
    }
    function bootMessage() {
        if (!status.isConnected) return;
        if (document.querySelector(".desk")) { settleBoot(); return; }
        const retry = status.querySelector("button");
        status.querySelector("p").textContent = copy[broken ? 1 : 0]; retry.textContent = copy[2];
        retry.hidden = !broken; status.hidden = false;
    }
    status.querySelector("button").onclick = () => location.reload();
    function finish() {
        closed = true; cancelAnimationFrame(raf); clearTimeout(hardTimer); clearTimeout(fadeTimer);
        stopCoverListeners(); cover.remove(); bootMessage(); settleBoot();
    }
    function immediately() { finish(); }
    function firstKey(event) {
        if (event.isComposing || ["Shift","Control","Alt","Meta"].includes(event.key)) return;
        // Tab proceeds normally. Other keys dismiss without operating a control still behind the cover.
        if (event.key !== "Tab") { event.preventDefault(); event.stopImmediatePropagation(); }
        finish();
    }
    function onFocus(event) { if (event.target?.closest?.(".desk")) finish(); }
    function visibility() { if (document.hidden) finish(); }
    function preference() { if (media.matches) finish(); }
    function bootError(event) {
        if (document.querySelector(".desk")) return;
        // Ignore failed optional assets such as fonts/favicons, but never conceal a bootstrap failure.
        if (event.type === "error" && event.target !== window &&
            event.target?.tagName !== "SCRIPT" && !event.target?.href?.match(/\.(?:wasm|js)(?:[?#]|$)/)) return;
        broken = true; finish();
    }
    function inspect() {
        if (!closed && document.querySelector('.desk [role="alert"],.update-dialog,.window-confirm')) finish();
        settleBoot();
    }
    // This observer lives only until the application has mounted and the cover has gone.
    observer = new MutationObserver(inspect);
    observer.observe(document.body, {childList:true,subtree:true});
    window.addEventListener("error", bootError, true);
    window.addEventListener("unhandledrejection", bootError);
    // If the WASM entry never mounts (slow/disconnected device), continue showing the
    // normal loading hint, then offer Retry. A late successful mount removes it.
    supportTimer = setTimeout(() => { if (!document.querySelector(".desk")) { broken = true; finish(); } }, 12000);
    const navigation = performance.getEntriesByType("navigation")[0]?.type;
    if (seen || navigation === "back_forward" || navigation === "reload" || document.hidden ||
        media.matches || pref.mode === "off" || pref.panels === false) { finish(); return; }
    const unit = x=>Math.max(0,Math.min(1,x));
    const curve = (t,a,b)=>{const x=unit((t-a)/(b-a));return x*x*(3-2*x)};
    function dash(el,p) {
        el.setAttribute("stroke-dasharray",p.toFixed(6)+" 205");
        el.setAttribute("visibility",p>0?"visible":"hidden");
    }
    // Same spines, relative phase timing and rigid transform as the approved 1760ms
    // master. Only the wall-clock length/hold changes to suit frequent app launches.
    function draw(t) {
        if (t >= 1760) {
            els.pose.removeAttribute("transform"); els.fill.removeAttribute("mask"); els.ink.setAttribute("visibility","hidden"); return;
        }
        dash(els.main,100*curve(t,100,1330)); dash(els.upper,100*curve(t,795,1550));
        dash(els.trace,38*curve(t,105,800)); els.ink.setAttribute("opacity",(1-curve(t,740,1125)).toFixed(6));
        const glide=1-curve(t,160,1760);
        els.pose.setAttribute("transform","translate("+(2.5*glide).toFixed(6)+" "+(-1.55*glide).toFixed(6)+") rotate("+(-1.05*glide).toFixed(6)+" 33 42)");
    }
    function frame(now) {
        if (closed) return;
        const elapsed = Math.max(0, now-started);
        draw(elapsed/duration*1760);
        if (elapsed < duration+95) { raf=requestAnimationFrame(frame); return; }
        bootMessage(); cover.setAttribute("data-leaving",""); fadeTimer=setTimeout(finish,140);
    }
    draw(0); cover.hidden=false;
    cover.addEventListener("click", immediately);
    window.addEventListener("keydown", firstKey, true); window.addEventListener("focusin", onFocus, true);
    document.addEventListener("visibilitychange", visibility);window.addEventListener("pagehide", immediately);
    media.addEventListener("change", preference);
    hardTimer=setTimeout(finish,maxCover); raf=requestAnimationFrame(frame); inspect();
})();
