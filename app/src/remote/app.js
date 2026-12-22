"use strict";
// Every text comes from the app or the game: it is only ever written with textContent.
const $ = (id) => document.getElementById(id);
const el = (tag, cls, text) => {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
};
let view = null, page = 0, layout = "", auto = null, source = null, cells = [];

// Id of this screen, kept by the browser: the app remembers its page.
const me = (() => {
  const fresh = Array.from(crypto.getRandomValues(new Uint8Array(8)), (b) => b.toString(16).padStart(2, "0")).join("");
  try {
    const old = localStorage.getItem("screen");
    if (/^[0-9a-f]{16}$/.test(old)) return old;
    localStorage.setItem("screen", fresh);
  } catch {}
  return fresh;
})();
const device = (() => {
  const small = Math.min(screen.width, screen.height) < 600;
  const touch = navigator.maxTouchPoints > 1 && /Android|iPhone|iPad|Macintosh/.test(navigator.userAgent);
  return touch ? (small ? "phone" : "tablet") : "computer";
})();
// Page kept by this screen (null: follows the app), and until when a local change wins over the app's answer.
let fixed = null, localUntil = 0;

const post = (path, body) => fetch(path, {
  method: "POST", headers: { "Content-Type": "application/json", "X-Sc-Hub": "1" }, body: JSON.stringify(body),
});
const command = (c) => post("/api/command", c).then((r) => { if (r.status === 401) askCode(); }).catch(() => {});

function askCode(message) {
  if (source) source.close();
  source = null;
  $("pair").hidden = false;
  $("grid").hidden = $("alerts").hidden = true;
  $("tabs").replaceChildren();
  $("pin").hidden = true;
  $("status").textContent = "";
  $("error").textContent = message || "";
}

async function pair(code) {
  try {
    const r = await post("/api/pair", { code });
    if (r.ok) return listen();
    askCode(r.status === 429 ? "Trop d'essais, patientez 30 s · Too many tries, wait 30 s" : "Code incorrect · Wrong code");
  } catch { askCode("Connexion impossible · Cannot connect"); }
}

function listen() {
  $("pair").hidden = true;
  $("grid").hidden = $("alerts").hidden = false;
  if (source) source.close();
  source = new EventSource(`/api/events?screen=${me}&device=${device}`);
  source.onmessage = (e) => { if (e.data) show(JSON.parse(e.data)); };
  source.onerror = async () => {
    $("status").textContent = "…";
    // Closed for good: wrong code, or the app is off. Keep trying in the second case.
    if (!source || source.readyState !== EventSource.CLOSED) return;
    const again = source;
    try {
      const r = await fetch("/api/events", { signal: AbortSignal.timeout(3000) });
      if (r.body) r.body.cancel();
      if (r.status === 401) return askCode();
    } catch {}
    setTimeout(() => { if (source === again) listen(); }, 2000);
  };
}

function show(v) {
  view = v;
  document.documentElement.lang = v.lang;
  for (const [k, c] of Object.entries(v.colors)) document.documentElement.style.setProperty("--" + k, c);
  // The app moved to the page of a new situation: follow it, unless it is already open.
  if (v.auto !== auto) {
    auto = v.auto;
    if (auto !== null) page = auto;
  }
  if (Date.now() > localUntil) fixed = v.fixed[me] ?? null;
  if (fixed !== null) page = fixed;
  page = Math.min(page, v.pages.length - 1);
  $("status").textContent = v.status[0];
  $("status").style.color = v.status[1];
  $("alerts").replaceChildren(...v.alerts.map(([title, detail, color]) => {
    const d = el("div");
    d.style.setProperty("--c", color);
    d.append(el("span", "", title), el("span", "", detail));
    return d;
  }));
  const tabs = $("tabs");
  while (tabs.children.length > v.pages.length) tabs.lastChild.remove();
  v.pages.forEach((p, i) => {
    let b = tabs.children[i];
    if (!b) {
      b = el("button");
      b.onclick = () => { page = i; if (fixed !== null) keep(i); else show(view); };
      tabs.append(b);
    }
    if (b.textContent !== p.name) b.textContent = p.name;
    b.setAttribute("aria-current", i === page);
  });
  const pin = $("pin");
  pin.hidden = v.pages.length < 2;
  pin.textContent = fixed !== null ? v.words.fixed : v.words.free;
  pin.setAttribute("aria-pressed", fixed !== null);
  grid(v.pages[page] ? v.pages[page].items : []);
}

// Keeps page `i` on this screen, or frees it (null).
function keep(i) {
  fixed = i;
  localUntil = Date.now() + 1000;
  command({ do: "page", screen: me, page: i === null ? 0 : view.pages[i].id });
  show(view);
}

function grid(items) {
  const g = $("grid"), cols = Math.max(2, Math.floor((innerWidth - 8) / 158));
  // Cells are only rebuilt when the page changes, so a finger never loses its key.
  const now = cols + "|" + page + "|" + items.map((i) => [i.t, i.id, i.w, i.h].join()).join(";");
  if (now !== layout) {
    layout = now;
    g.style.gridTemplateColumns = `repeat(${cols}, minmax(0, 1fr))`;
    cells = items.map((i) => {
      const e = i.t === "act" ? key() : el("section", "m");
      e.style.gridColumn = `span ${Math.min(i.w, cols)}`;
      e.style.gridRow = `span ${i.h}`;
      return { e, last: "" };
    });
    g.replaceChildren(...cells.map((c) => c.e));
  }
  items.forEach((i, n) => {
    const c = cells[n], data = JSON.stringify(i);
    if (data === c.last) return;
    c.last = data;
    c.e.style.setProperty("--c", i.c);
    c.e.item = i;
    ({ act: paintKey, chk: paintList, info: paintInfo })[i.t](c.e, i);
  });
}

function key() {
  const e = el("button", "m key");
  e.append(el("span"), el("small"));
  let timer = null;
  const release = () => { clearTimeout(timer); timer = null; e.classList.remove("hold"); };
  e.onclick = () => { if (!e.item.danger) command({ do: "action", id: e.item.id }); };
  e.onpointerdown = () => {
    if (!e.item.danger || e.disabled) return;
    release();
    e.classList.add("hold");
    timer = setTimeout(() => { release(); command({ do: "action", id: e.item.id, held: true }); }, 1000);
  };
  e.onpointerup = e.onpointercancel = e.onpointerleave = release;
  e.oncontextmenu = (ev) => ev.preventDefault();
  return e;
}

function paintKey(e, i) {
  e.disabled = !i.on;
  e.firstChild.textContent = i.label;
  e.lastChild.textContent = i.state[0];
  e.lastChild.style.setProperty("--c2", i.state[1]);
}

function paintList(e, i) {
  const old = e.querySelector(".steps"), top = old ? old.scrollTop : 0;
  const steps = el("div", "steps");
  i.steps.forEach(([label, done, next], n) => {
    const s = el("div", "step" + (done ? " done" : next ? " next" : ""), label);
    s.onclick = () => command({ do: "toggle", list: i.list, step: n });
    steps.append(s);
  });
  e.replaceChildren(el("h2", "", i.title));
  if (i.empty) return e.append(el("div", "none", i.empty));
  const start = el("button", "", i.start);
  start.onclick = () => command({ do: "start", list: i.list });
  e.append(steps, start);
  steps.scrollTop = top;
}

function paintInfo(e, i) {
  e.replaceChildren(el("h2", "", i.title));
  if (i.empty) return e.append(el("div", "none", i.empty));
  const tint = (x, c) => { if (c) x.style.setProperty("--c2", c); return x; };
  if (i.big) {
    const b = tint(el("div", "big", i.big[0]), i.big[2]);
    b.append(el("small", "", i.big[1]));
    e.append(b);
  }
  for (const [text, color, large] of i.lines || []) e.append(tint(el("div", large ? "line l" : "line", text), color));
  for (const [cap, value, ratio, color] of i.bars || []) {
    e.append(row(cap, value, color));
    const bar = tint(el("div", "bar"), color), fill = el("i");
    fill.style.width = Math.max(0, Math.min(1, ratio || 0)) * 100 + "%";
    bar.append(fill);
    e.append(bar);
  }
  for (const [cap, value, color] of i.rows || []) e.append(row(cap, value, color));
  if (i.spark && i.spark.length > 1) e.append(spark(i.spark, i.c));
}

function row(cap, value, color) {
  const r = el("div", "row"), b = el("b", "", value);
  if (color) b.style.setProperty("--c2", color);
  r.append(el("span", "", cap), b);
  return r;
}

function spark(values, color) {
  const ns = "http://www.w3.org/2000/svg", s = document.createElementNS(ns, "svg"), l = document.createElementNS(ns, "polyline");
  s.setAttribute("viewBox", "0 0 100 30");
  s.setAttribute("preserveAspectRatio", "none");
  l.setAttribute("points", values.map((v, n) => `${(n / (values.length - 1)) * 100},${28 - v * 26}`).join(" "));
  l.setAttribute("fill", "none");
  l.setAttribute("stroke", color);
  l.setAttribute("stroke-width", "1.6");
  l.setAttribute("vector-effect", "non-scaling-stroke");
  s.append(l);
  return s;
}

$("pin").onclick = () => keep(fixed === null ? page : null);
$("pair").onsubmit = (e) => { e.preventDefault(); pair($("code").value); };
addEventListener("resize", () => { if (view) show(view); });

// The code of the QR code sits after "#": browsers never send that part over the network.
const code = location.hash.slice(1);
if (code) {
  history.replaceState(null, "", "/");
  pair(code);
} else {
  fetch("/api/events", { signal: AbortSignal.timeout(4000) }).then((r) => {
    if (r.body) r.body.cancel();
    if (r.status === 401) askCode(); else listen();
  }).catch(() => listen());
}
