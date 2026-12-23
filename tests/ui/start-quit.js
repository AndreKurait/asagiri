// parity: macos windows linux
// #368, #703: Settings → General offers "Start Asagiri at sign-in" on
// macOS, Windows and Linux, and "Stop the engine when Asagiri quits" on
// Windows and Linux; macOS keeps that switch under Resources, beside the VM
// it stops (stopEngineOnQuit). Per-system defaults before prefs arrive,
// setpref messages on click, and host updates.
const R = [];
const t = (name, fn) => { try { fn(); R.push("PASS " + name); } catch (e) { R.push("FAIL " + name + ": " + e.message); } };
const eq = (a, b, m) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(m + ": got " + JSON.stringify(a) + " want " + JSON.stringify(b)); };
const seen = (el) => !!el && !el.closest("[hidden]") && getComputedStyle(el).display !== "none";
const pressed = (attr, v) => document.querySelector(`#content [${attr}="${v}"]`)?.getAttribute("aria-pressed");
const MAC = window.ASAGIRI_OS !== "windows" && window.ASAGIRI_OS !== "linux";
const QUIT = MAC ? { tab: "resources", attr: "data-stoponquit", pref: "stopEngineOnQuit" } : { tab: "general", attr: "data-stopquit", pref: "stopOnQuit" };
const tab = (name) => { prefs.tab = name; show("settings"); };
const login = () => { tab("general"); return { loginOff: pressed("data-startlogin", "0"), loginOn: pressed("data-startlogin", "1") }; };
const quit = () => { tab(QUIT.tab); return { quitOff: pressed(QUIT.attr, "0"), quitOn: pressed(QUIT.attr, "1") }; };
const state = () => ({ ...login(), ...quit() });

prefs.tab = "general";
delete prefs.startAtLogin;
delete prefs.stopOnQuit;
delete prefs.stopEngineOnQuit;

const items = [];
for (const [name, where, attr] of [["startAtLogin", "general", "data-startlogin"], ["stopOnQuit", QUIT.tab, QUIT.attr]]) {
  tab(where);
  for (const v of ["0", "1"]) {
    if (seen(document.querySelector(`#content [${attr}="${v}"]`))) items.push(`settings ${name} ${v}`);
  }
}

t("defaults match the system before prefs arrive", () => {
  const defaultLogin = window.ASAGIRI_OS !== "linux";
  eq(state(), {
    loginOff: String(!defaultLogin),
    loginOn: String(defaultLogin),
    quitOff: "true",
    quitOn: "false",
  }, "defaults");
  tab("general");
  if (!(document.querySelector("#content .settings")?.textContent || "").includes("Start Asagiri at sign-in")) throw new Error("missing Start Asagiri at sign-in label");
  tab(QUIT.tab);
  if (!(document.querySelector("#content .settings")?.textContent || "").includes("Stop the engine when Asagiri quits")) throw new Error("missing Stop the engine when Asagiri quits label");
});

t("toggling Start Asagiri at sign-in updates aria-pressed and sends setpref", () => {
  tab("general");
  sent.length = 0;
  document.querySelector('#content [data-startlogin="0"]').click();
  eq([pressed("data-startlogin", "0"), pressed("data-startlogin", "1")], ["true", "false"], "startAtLogin off");
  document.querySelector('#content [data-startlogin="1"]').click();
  eq([pressed("data-startlogin", "0"), pressed("data-startlogin", "1")], ["false", "true"], "startAtLogin on");
  eq(
    sent.filter((x) => x.type === "setpref" && x.name === "startAtLogin").map((x) => x.value),
    [false, true],
    "startAtLogin setpref",
  );
});

t("host prefs event updates or reverts both toggles", () => {
  asagiri.on({ type: "prefs", prefs: { tab: "general", startAtLogin: false, [QUIT.pref]: true } });
  eq(state(), { loginOff: "true", loginOn: "false", quitOff: "false", quitOn: "true" }, "host prefs applied");
});

t("toggling Stop the engine when Asagiri quits updates aria-pressed and sends setpref", () => {
  tab(QUIT.tab);
  sent.length = 0;
  document.querySelector(`#content [${QUIT.attr}="0"]`).click();
  eq([pressed(QUIT.attr, "0"), pressed(QUIT.attr, "1")], ["true", "false"], QUIT.pref + " off");
  document.querySelector(`#content [${QUIT.attr}="1"]`).click();
  eq([pressed(QUIT.attr, "0"), pressed(QUIT.attr, "1")], ["false", "true"], QUIT.pref + " on");
  eq(
    sent.filter((x) => x.type === "setpref" && x.name === QUIT.pref).map((x) => x.value),
    [false, true],
    QUIT.pref + " setpref",
  );
});

report([...R, ...items.map((x) => "ITEM " + x)]);
