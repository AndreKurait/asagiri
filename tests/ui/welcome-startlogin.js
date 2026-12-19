// parity: macos windows linux
// The Mac's welcome (Kiri-1055): "Start Asagiri at sign-in" is a choice there, the
// same Off/On as Settings → Appearance, on by default; a pick is saved as the
// startAtLogin preference, and Continue still closes the dialog.
const R = [];
const t = (name, fn) => { try { fn(); R.push("PASS " + name); } catch (e) { R.push("FAIL " + name + ": " + e.message); } };
const dlg = () => document.querySelector('[aria-labelledby="welcome-title"]');
const seg = (v) => dlg()?.querySelector(`[data-startlogin="${v}"]`);
const MAC = !window.ASAGIRI_OS || window.ASAGIRI_OS === "macos";
const items = [];
const logins = () => sent.filter((m) => m.type === "setpref" && m.name === "startAtLogin");

asagiri.on({ type: "welcome" });
if (!MAC) {
  t("the welcome has no Start Asagiri at sign-in row on Windows and Linux", () => {
    if (!dlg()) throw new Error("no welcome");
    if (seg(0) || seg(1) || dlg().textContent.includes("Start Asagiri at sign-in")) throw new Error("row shown: " + dlg().textContent);
    document.getElementById("welcome-go").click();
    if (dlg()) throw new Error("still open");
  });
}
if (MAC) {
if (seg(0)) items.push("welcome start at sign-in");
t("the welcome offers Start Asagiri at sign-in, on", () => {
  if (!dlg()) throw new Error("no welcome");
  if (!dlg().textContent.includes("Start Asagiri at sign-in") || !dlg().textContent.includes("Start Asagiri in the background when you sign in.")) throw new Error(dlg().textContent);
  if (seg(1)?.getAttribute("aria-pressed") !== "true" || seg(0)?.getAttribute("aria-pressed") !== "false") throw new Error("not On by default");
  if (seg(1).textContent !== "On" || seg(0).textContent !== "Off") throw new Error("labels");
});
t("Off is saved as startAtLogin false and shows pressed", () => {
  seg(0).click();
  if (logins().at(-1)?.value !== false) throw new Error(JSON.stringify(sent.at(-1)));
  if (seg(0).getAttribute("aria-pressed") !== "true" || seg(1).getAttribute("aria-pressed") !== "false") throw new Error("not shown");
});
t("On again is saved as true", () => {
  seg(1).click();
  if (logins().at(-1)?.value !== true || seg(1).getAttribute("aria-pressed") !== "true") throw new Error("not saved");
  seg(0).click();
});
t("the dialog stays open while choosing, and Continue closes it", () => {
  if (!dlg()) throw new Error("closed early");
  document.getElementById("welcome-go").click();
  if (dlg()) throw new Error("still open");
  if (logins().at(-1)?.value !== false) throw new Error("the Off was lost");
});
t("each click sends exactly one setpref", () => {
  asagiri.on({ type: "prefs", prefs: { startAtLogin: true } });
  asagiri.on({ type: "welcome" });
  for (const v of [0, 1, 1, 0]) {
    const before = logins().length;
    seg(v).click();
    if (logins().length !== before + 1) throw new Error(`click ${v}: ${logins().length - before} setpref messages`);
    if (logins().at(-1).value !== (v === 1)) throw new Error("wrong value: " + JSON.stringify(logins().at(-1)));
  }
  document.getElementById("welcome-go").click();
});
t("a startAtLogin false from the host shows Off pressed when the welcome opens", () => {
  asagiri.on({ type: "prefs", prefs: { startAtLogin: false } });
  asagiri.on({ type: "welcome" });
  if (!dlg()) throw new Error("no welcome");
  if (seg(0)?.getAttribute("aria-pressed") !== "true" || seg(1)?.getAttribute("aria-pressed") !== "false") throw new Error("Off not pressed");
  document.getElementById("welcome-go").click();
});
}

report([...R, ...items.map((x) => "ITEM " + x)]);
