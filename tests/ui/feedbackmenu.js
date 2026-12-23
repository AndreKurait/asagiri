// parity: macos windows linux
// The status bar's Feedback button: a menu over it with the place feedback
// goes, a GitHub issue on Asagiri's repository (Asagiri has no forum). The row
// asks the app to open that one address (weburl.rs allows it). Run with
// scripts/ui-test.py.
const R = [];
const t = (name, fn) => { try { fn(); R.push("PASS " + name); } catch (e) { R.push("FAIL " + name + ": " + e.message); } };
const eq = (a, b, m) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(m + ": got " + JSON.stringify(a) + " want " + JSON.stringify(b)); };
const fbBtn = () => $("statusbar").querySelector("[data-feedback]");
const fbM = () => $("fb-menu");
const fbRows = () => [...(fbM()?.querySelectorAll("[role=menuitem]") || [])];

show("containers");

t("Feedback is a button that opens a menu, and goes nowhere by itself", () => {
  eq([fbBtn()?.textContent.trim(), fbBtn().getAttribute("aria-haspopup"), fbBtn().getAttribute("aria-expanded")], ["Feedback", "menu", "false"], "the button");
  sent.length = 0;
  fbBtn().click();
  eq([!!fbM(), sent.some((x) => x.type === "open")], [true, false], "a menu, nothing opened yet");
  eq(fbBtn().getAttribute("aria-expanded"), "true", "expanded");
});

t("the menu: GitHub issue, with a mark, a name and a line", () => {
  eq(fbM().querySelector(".hd")?.textContent, "Feedback", "its heading");
  eq(fbRows().map((b) => [b.querySelector("b").textContent, b.querySelector("small").textContent, b.dataset.open]), [
    ["GitHub issue", "Report a bug or ask for a feature.", "https://github.com/AndreKurait/asagiri/issues/new"]], "the one place");
  eq(fbRows().map((b) => b.querySelector(".tile path")?.getAttribute("d")), [PH.github], "its mark");
  eq(fbM().querySelectorAll("img, image, [src], [href]").length, 0, "nothing to load");
  for (const b of fbRows()) R.push(`ITEM feedback menu: ${b.querySelector("b").textContent}`);
});

t("it sits over the button, inside the window, and the first row has the focus", () => {
  const m = fbM().getBoundingClientRect(), b = fbBtn().getBoundingClientRect();
  eq(m.bottom <= b.top && m.top >= 0 && m.left >= 0 && m.right <= innerWidth, true, `over the button: ${JSON.stringify([m.top, m.bottom, m.left, m.right, b.top])}`);
  eq(Math.abs(m.right - b.right) <= 1, true, "its far edge under the button's");
  eq(document.activeElement, fbRows()[0], "the first row");
});

t("the status bar drawn again leaves the menu open", () => {
  renderStatus();
  asagiri.on({ type: "state", state: "running" });
  eq([!!fbM(), fbBtn().getAttribute("aria-expanded")], [true, "true"], "still open");
});

t("the row opens its place and closes the menu", () => {
  sent.length = 0;
  fbRows()[0].click();
  eq(sent.filter((x) => x.type === "open").map((x) => x.name), ["https://github.com/AndreKurait/asagiri/issues/new"], "a new issue, once");
  eq([!!fbM(), fbBtn().getAttribute("aria-expanded")], [false, "false"], "closed");
});

t("pressed again, Escape, or a click elsewhere closes it and opens nothing", () => {
  sent.length = 0;
  fbBtn().click(); fbBtn().click();
  eq(!!fbM(), false, "pressed again");
  fbBtn().click(); document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  eq([!!fbM(), document.activeElement === fbBtn()], [false, true], "Escape, and the focus back on the button");
  fbBtn().click(); document.querySelector("main").click();
  eq(!!fbM(), false, "a click elsewhere");
  eq(sent.some((x) => x.type === "open"), false, "nothing opened");
});

t("the arrow keys keep the focus on the one row", () => {
  fbBtn().click();
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
  eq(document.activeElement, fbRows()[0], "down");
  document.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
  eq(document.activeElement, fbRows()[0], "up");
  closeMenu();
});

report(R);
