// runBtn(name) takes one argument: the image's Run button is the same whichever page draws it, so no caller
// passes a second one (the type checker's "expected 1 arguments, but got 2", Kiri-638).
const R = [];
const t = (name, fn) => { try { fn(); R.push("PASS " + name); } catch (e) { R.push("FAIL " + name + ": " + e.message); } };
const SRC = [...document.scripts].map((s) => s.textContent).join("\n");
t("runBtn is declared with one parameter", () => {
  if (runBtn.length !== 1) throw new Error("runBtn.length is " + runBtn.length);
});
t("no call passes runBtn a second argument", () => {
  const calls = [...SRC.matchAll(/(?<!function )\brunBtn\(([^()]*)\)/g)].map((m) => m[1]);
  if (calls.length < 2) throw new Error("found " + calls.length + " calls, expected the image page's and the list's");
  const extra = calls.filter((a) => a.includes(","));
  if (extra.length) throw new Error("extra arguments: runBtn(" + extra.join("), runBtn(") + ")");
});
report(R);
